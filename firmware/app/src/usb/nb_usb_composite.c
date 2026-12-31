/*
 * Copyright 2026 NearlyBench Contributors
 * SPDX-License-Identifier: Apache-2.0
 *
 * Zephyr USB-next Composite Device (WebUSB Bulk + 2x CDC-ACM) targeting
 * NXP MCX N947 High-Speed USB1 PHY (`udc-mcux-ehci`).
 */

#include "usb/nb_usb_composite.h"

#include <string.h>

#include <zephyr/device.h>
#include <zephyr/drivers/usb/udc.h>
#include <zephyr/kernel.h>
#include <zephyr/logging/log.h>
#include <zephyr/sys/atomic.h>
#include <zephyr/sys/byteorder.h>
#include <zephyr/sys/ring_buffer.h>
#include <zephyr/usb/bos.h>
#include <zephyr/usb/msos_desc.h>
#include <zephyr/usb/usbd.h>

#if IS_ENABLED(CONFIG_DAP_BACKEND_USB)
#include <zephyr/dap/dap_link.h>
#endif

LOG_MODULE_REGISTER(nb_usb, LOG_LEVEL_INF);

/* Placeholder Open-Source / Development VID:PID (replace with pid.codes VID:PID before release) */
#define NB_USB_VID 0x1209U
#define NB_USB_PID 0x4E42U /* "NB" */

#define NB_WEBUSB_VENDOR_CODE  0x01U
#define NB_WEBUSB_LANDING_PAGE 0x01U
#define NB_MSOS2_VENDOR_CODE   0x02U
#define NB_MSOS2_OS_VERSION    0x0A000000UL /* Windows 10+ */

#define WEBUSB_REQ_GET_URL     0x02U
#define WEBUSB_DESC_TYPE_URL   0x03U
#define WEBUSB_URL_PREFIX_HTTPS 0x01U

/* Unique Device Interface GUID {7E9C4B10-3D52-4A8F-B61E-9C4E42454E43} */
#define NB_WEBUSB_INTERFACE_GUID                                             \
	'{', 0x00, '7', 0x00, 'E', 0x00, '9', 0x00, 'C', 0x00, '4', 0x00,    \
	'B', 0x00, '1', 0x00, '0', 0x00, '-', 0x00, '3', 0x00, 'D', 0x00,    \
	'5', 0x00, '2', 0x00, '-', 0x00, '4', 0x00, 'A', 0x00, '8', 0x00,    \
	'F', 0x00, '-', 0x00, 'B', 0x00, '6', 0x00, '1', 0x00, 'E', 0x00,    \
	'-', 0x00, '9', 0x00, 'C', 0x00, '4', 0x00, 'E', 0x00, '4', 0x00,    \
	'2', 0x00, '4', 0x00, '5', 0x00, '4', 0x00, 'E', 0x00, '4', 0x00,    \
	'3', 0x00, '}', 0x00, 0x00, 0x00, 0x00, 0x00

#define NB_WEBUSB_FLAG_ENABLED     0
#define NB_WEBUSB_FLAG_OUT_ENGAGED 1
#define NB_WEBUSB_FLAG_IN_ENGAGED  2

/* ============================================================================
 * Custom WebUSB Vendor Bulk Class (Interface 0: EP 0x01 OUT / 0x81 IN)
 * ============================================================================ */

struct nb_webusb_desc {
	struct usb_if_descriptor if0;
	struct usb_ep_descriptor if0_out_ep;
	struct usb_ep_descriptor if0_in_ep;
	struct usb_ep_descriptor if0_hs_out_ep;
	struct usb_ep_descriptor if0_hs_in_ep;
	struct usb_desc_header nil_desc;
};

static struct nb_webusb_desc webusb_desc = {
	.if0 = {
		.bLength = sizeof(struct usb_if_descriptor),
		.bDescriptorType = USB_DESC_INTERFACE,
		.bInterfaceNumber = 0,
		.bAlternateSetting = 0,
		.bNumEndpoints = 2,
		.bInterfaceClass = USB_BCC_VENDOR,
		.bInterfaceSubClass = 0x00,
		.bInterfaceProtocol = 0x00,
		.iInterface = 0,
	},
	.if0_out_ep = {
		.bLength = sizeof(struct usb_ep_descriptor),
		.bDescriptorType = USB_DESC_ENDPOINT,
		.bEndpointAddress = 0x01,
		.bmAttributes = USB_EP_TYPE_BULK,
		.wMaxPacketSize = sys_cpu_to_le16(64),
		.bInterval = 0x00,
	},
	.if0_in_ep = {
		.bLength = sizeof(struct usb_ep_descriptor),
		.bDescriptorType = USB_DESC_ENDPOINT,
		.bEndpointAddress = 0x81,
		.bmAttributes = USB_EP_TYPE_BULK,
		.wMaxPacketSize = sys_cpu_to_le16(64),
		.bInterval = 0x00,
	},
	.if0_hs_out_ep = {
		.bLength = sizeof(struct usb_ep_descriptor),
		.bDescriptorType = USB_DESC_ENDPOINT,
		.bEndpointAddress = 0x01,
		.bmAttributes = USB_EP_TYPE_BULK,
		.wMaxPacketSize = sys_cpu_to_le16(512),
		.bInterval = 0x00,
	},
	.if0_hs_in_ep = {
		.bLength = sizeof(struct usb_ep_descriptor),
		.bDescriptorType = USB_DESC_ENDPOINT,
		.bEndpointAddress = 0x81,
		.bmAttributes = USB_EP_TYPE_BULK,
		.wMaxPacketSize = sys_cpu_to_le16(512),
		.bInterval = 0x00,
	},
	.nil_desc = {
		.bLength = 0,
		.bDescriptorType = 0,
	},
};

static const struct usb_desc_header *webusb_fs_desc[] = {
	(struct usb_desc_header *)&webusb_desc.if0,
	(struct usb_desc_header *)&webusb_desc.if0_out_ep,
	(struct usb_desc_header *)&webusb_desc.if0_in_ep,
	(struct usb_desc_header *)&webusb_desc.nil_desc,
};

static const struct usb_desc_header *webusb_hs_desc[] = {
	(struct usb_desc_header *)&webusb_desc.if0,
	(struct usb_desc_header *)&webusb_desc.if0_hs_out_ep,
	(struct usb_desc_header *)&webusb_desc.if0_hs_in_ep,
	(struct usb_desc_header *)&webusb_desc.nil_desc,
};

struct nb_webusb_priv {
	struct nb_webusb_desc *const desc;
	const struct usb_desc_header **const fs_desc;
	const struct usb_desc_header **const hs_desc;
	atomic_t state;
};

static struct nb_webusb_priv webusb_priv = {
	.desc = &webusb_desc,
	.fs_desc = webusb_fs_desc,
	.hs_desc = webusb_hs_desc,
};

RING_BUF_DECLARE(g_webusb_rx_rb, 4096);
K_SEM_DEFINE(g_webusb_rx_sem, 0, 1);
K_SEM_DEFINE(g_webusb_tx_done, 0, 1);
K_MUTEX_DEFINE(g_webusb_tx_lock);

static struct usbd_class_data *g_webusb_c_data;

static uint8_t webusb_get_bulk_out(struct usbd_class_data *const c_data)
{
	struct nb_webusb_priv *priv = usbd_class_get_private(c_data);
	struct usbd_context *uds_ctx = usbd_class_get_ctx(c_data);

	return (usbd_bus_speed(uds_ctx) == USBD_SPEED_HS)
		? priv->desc->if0_hs_out_ep.bEndpointAddress
		: priv->desc->if0_out_ep.bEndpointAddress;
}

static uint8_t webusb_get_bulk_in(struct usbd_class_data *const c_data)
{
	struct nb_webusb_priv *priv = usbd_class_get_private(c_data);
	struct usbd_context *uds_ctx = usbd_class_get_ctx(c_data);

	return (usbd_bus_speed(uds_ctx) == USBD_SPEED_HS)
		? priv->desc->if0_hs_in_ep.bEndpointAddress
		: priv->desc->if0_in_ep.bEndpointAddress;
}

static size_t webusb_get_mps(struct usbd_class_data *const c_data)
{
	struct usbd_context *uds_ctx = usbd_class_get_ctx(c_data);

	return (usbd_bus_speed(uds_ctx) == USBD_SPEED_HS) ? 512U : 64U;
}

static int webusb_enqueue_out(struct usbd_class_data *const c_data)
{
	struct nb_webusb_priv *priv = usbd_class_get_private(c_data);
	struct net_buf *buf;
	int err;

	if (!atomic_test_bit(&priv->state, NB_WEBUSB_FLAG_ENABLED)) {
		return -EPERM;
	}
	if (atomic_test_and_set_bit(&priv->state, NB_WEBUSB_FLAG_OUT_ENGAGED)) {
		return 0;
	}

	buf = usbd_ep_buf_alloc(c_data, webusb_get_bulk_out(c_data), webusb_get_mps(c_data));
	if (buf == NULL) {
		atomic_clear_bit(&priv->state, NB_WEBUSB_FLAG_OUT_ENGAGED);
		return -ENOMEM;
	}

	err = usbd_ep_enqueue(c_data, buf);
	if (err) {
		atomic_clear_bit(&priv->state, NB_WEBUSB_FLAG_OUT_ENGAGED);
		net_buf_unref(buf);
	}
	return err;
}

static int webusb_request_cb(struct usbd_class_data *const c_data,
			     struct net_buf *const buf, const int err)
{
	struct udc_buf_info *bi = (struct udc_buf_info *)net_buf_user_data(buf);
	struct nb_webusb_priv *priv = usbd_class_get_private(c_data);

	if (bi->ep == webusb_get_bulk_out(c_data)) {
		atomic_clear_bit(&priv->state, NB_WEBUSB_FLAG_OUT_ENGAGED);
		if (err == 0 && buf->len > 0) {
			ring_buf_put(&g_webusb_rx_rb, buf->data, buf->len);
			k_sem_give(&g_webusb_rx_sem);
		}
		net_buf_unref(buf);
		if (err == 0) {
			(void)webusb_enqueue_out(c_data);
		}
		return 0;
	}

	if (bi->ep == webusb_get_bulk_in(c_data)) {
		atomic_clear_bit(&priv->state, NB_WEBUSB_FLAG_IN_ENGAGED);
		net_buf_unref(buf);
		k_sem_give(&g_webusb_tx_done);
		return 0;
	}

	net_buf_unref(buf);
	return 0;
}

static void webusb_enable_cb(struct usbd_class_data *const c_data)
{
	struct nb_webusb_priv *priv = usbd_class_get_private(c_data);

	g_webusb_c_data = c_data;
	atomic_set_bit(&priv->state, NB_WEBUSB_FLAG_ENABLED);
	LOG_INF("WebUSB Bulk interface enabled (%s speed)",
		usbd_bus_speed(usbd_class_get_ctx(c_data)) == USBD_SPEED_HS ? "HS" : "FS");
	(void)webusb_enqueue_out(c_data);
}

static void webusb_disable_cb(struct usbd_class_data *const c_data)
{
	struct nb_webusb_priv *priv = usbd_class_get_private(c_data);

	atomic_clear_bit(&priv->state, NB_WEBUSB_FLAG_ENABLED);
	atomic_clear_bit(&priv->state, NB_WEBUSB_FLAG_OUT_ENGAGED);
	atomic_clear_bit(&priv->state, NB_WEBUSB_FLAG_IN_ENGAGED);
	LOG_INF("WebUSB Bulk interface disabled");
}

static int webusb_init_cb(struct usbd_class_data *const c_data)
{
	g_webusb_c_data = c_data;
	return 0;
}

static const void *webusb_get_desc_cb(struct usbd_class_data *const c_data,
				      const enum usbd_speed speed)
{
	struct nb_webusb_priv *priv = usbd_class_get_private(c_data);

	return (speed == USBD_SPEED_HS) ? (const void *)priv->hs_desc : (const void *)priv->fs_desc;
}

static struct usbd_class_api nb_webusb_api = {
	.request = webusb_request_cb,
	.enable = webusb_enable_cb,
	.disable = webusb_disable_cb,
	.init = webusb_init_cb,
	.get_desc = webusb_get_desc_cb,
};

USBD_DEFINE_CLASS(nb_webusb, &nb_webusb_api, &webusb_priv, NULL);

/* ============================================================================
 * BOS Descriptors: USB 2.0 Extension, WebUSB Capability, MS OS 2.0 (WinUSB)
 * ============================================================================ */

static const struct usb_bos_capability_lpm nb_bos_lpm = {
	.bLength = sizeof(struct usb_bos_capability_lpm),
	.bDescriptorType = USB_DESC_DEVICE_CAPABILITY,
	.bDevCapabilityType = USB_BOS_CAPABILITY_EXTENSION,
	.bmAttributes = 0UL,
};
USBD_DESC_BOS_DEFINE(nb_desc_usbext, sizeof(nb_bos_lpm), &nb_bos_lpm);

struct nb_bos_webusb_desc {
	struct usb_bos_platform_descriptor platform;
	struct usb_bos_capability_webusb cap;
} __packed;

static const struct nb_bos_webusb_desc nb_bos_webusb = {
	.platform = {
		.bLength = sizeof(struct usb_bos_platform_descriptor)
			 + sizeof(struct usb_bos_capability_webusb),
		.bDescriptorType = USB_DESC_DEVICE_CAPABILITY,
		.bDevCapabilityType = USB_BOS_CAPABILITY_PLATFORM,
		.bReserved = 0,
		.PlatformCapabilityUUID = {
			0x38, 0xB6, 0x08, 0x34, 0xA9, 0x09, 0xA0, 0x47,
			0x8B, 0xFD, 0xA0, 0x76, 0x88, 0x15, 0xB6, 0x65,
		},
	},
	.cap = {
		.bcdVersion = sys_cpu_to_le16(0x0100),
		.bVendorCode = NB_WEBUSB_VENDOR_CODE,
		.iLandingPage = NB_WEBUSB_LANDING_PAGE,
	},
};

static const uint8_t nb_webusb_url[] = {
	18, WEBUSB_DESC_TYPE_URL, WEBUSB_URL_PREFIX_HTTPS,
	'n', 'e', 'a', 'r', 'l', 'y', 'b', 'e', 'n', 'c', 'h', '.', 'o', 'r', 'g',
};

static struct net_buf *nb_webusb_vreq_cb(const struct usbd_context *const ctx,
					 const struct usb_setup_packet *const setup)
{
	if (setup->wIndex == WEBUSB_REQ_GET_URL &&
	    USB_GET_DESCRIPTOR_INDEX(setup->wValue) == NB_WEBUSB_LANDING_PAGE) {
		uint16_t len = MIN(setup->wLength, sizeof(nb_webusb_url));
		struct net_buf *buf = usbd_ep_ctrl_data_in_alloc(ctx, len);

		if (buf == NULL) {
			return NULL;
		}
		net_buf_add_mem(buf, nb_webusb_url, len);
		return buf;
	}
	return NULL;
}

USBD_DESC_BOS_VREQ_DEFINE(nb_desc_webusb, sizeof(nb_bos_webusb), &nb_bos_webusb,
			  NB_WEBUSB_VENDOR_CODE, nb_webusb_vreq_cb, NULL);

struct nb_msosv2_set {
	struct msosv2_descriptor_set_header header;
	struct msosv2_function_subset_header subset_header;
	struct msosv2_compatible_id compatible_id;
	struct msosv2_guids_property guids_property;
} __packed;

static const struct nb_msosv2_set nb_msosv2_desc = {
	.header = {
		.wLength = sizeof(struct msosv2_descriptor_set_header),
		.wDescriptorType = MS_OS_20_SET_HEADER_DESCRIPTOR,
		.dwWindowsVersion = sys_cpu_to_le32(NB_MSOS2_OS_VERSION),
		.wTotalLength = sizeof(struct nb_msosv2_set),
	},
	/* Binds Interface 0 (WebUSB Vendor Bulk) to WinUSB while leaving CDC-ACM #1/#2 to usbser */
	.subset_header = {
		.wLength = sizeof(struct msosv2_function_subset_header),
		.wDescriptorType = MS_OS_20_SUBSET_HEADER_FUNCTION,
		.bFirstInterface = 0,
		.wSubsetLength = sizeof(struct msosv2_function_subset_header)
			       + sizeof(struct msosv2_compatible_id)
			       + sizeof(struct msosv2_guids_property),
	},
	.compatible_id = {
		.wLength = sizeof(struct msosv2_compatible_id),
		.wDescriptorType = MS_OS_20_FEATURE_COMPATIBLE_ID,
		.CompatibleID = {'W', 'I', 'N', 'U', 'S', 'B', 0x00, 0x00},
	},
	.guids_property = {
		.wLength = sizeof(struct msosv2_guids_property),
		.wDescriptorType = MS_OS_20_FEATURE_REG_PROPERTY,
		.wPropertyDataType = MS_OS_20_PROPERTY_DATA_REG_MULTI_SZ,
		.wPropertyNameLength = 42,
		.PropertyName = {DEVICE_INTERFACE_GUIDS_PROPERTY_NAME},
		.wPropertyDataLength = 80,
		.bPropertyData = {NB_WEBUSB_INTERFACE_GUID},
	},
};

struct nb_bos_msosv2_desc {
	struct usb_bos_platform_descriptor platform;
	struct usb_bos_capability_msos cap;
} __packed;

static const struct nb_bos_msosv2_desc nb_bos_msosv2 = {
	.platform = {
		.bLength = sizeof(struct usb_bos_platform_descriptor)
			 + sizeof(struct usb_bos_capability_msos),
		.bDescriptorType = USB_DESC_DEVICE_CAPABILITY,
		.bDevCapabilityType = USB_BOS_CAPABILITY_PLATFORM,
		.bReserved = 0,
		.PlatformCapabilityUUID = {
			0xDF, 0x60, 0xDD, 0xD8, 0x89, 0x45, 0xC7, 0x4C,
			0x9C, 0xD2, 0x65, 0x9D, 0x9E, 0x64, 0x8A, 0x9F,
		},
	},
	.cap = {
		.dwWindowsVersion = sys_cpu_to_le32(NB_MSOS2_OS_VERSION),
		.wMSOSDescriptorSetTotalLength = sys_cpu_to_le16(sizeof(nb_msosv2_desc)),
		.bMS_VendorCode = NB_MSOS2_VENDOR_CODE,
		.bAltEnumCode = 0x00,
	},
};

static struct net_buf *nb_msosv2_vreq_cb(const struct usbd_context *const ctx,
					 const struct usb_setup_packet *const setup)
{
	if (setup->bRequest == NB_MSOS2_VENDOR_CODE &&
	    setup->wIndex == MS_OS_20_DESCRIPTOR_INDEX) {
		uint16_t len = MIN(setup->wLength, sizeof(nb_msosv2_desc));
		struct net_buf *buf = usbd_ep_ctrl_data_in_alloc(ctx, len);

		if (buf == NULL) {
			return NULL;
		}
		net_buf_add_mem(buf, &nb_msosv2_desc, len);
		return buf;
	}
	return NULL;
}

USBD_DESC_BOS_VREQ_DEFINE(nb_desc_msosv2, sizeof(nb_bos_msosv2), &nb_bos_msosv2,
			  NB_MSOS2_VENDOR_CODE, nb_msosv2_vreq_cb, NULL);

/* ============================================================================
 * Composite USB Device Context (zephyr_udc0 -> MCX N947 USB1 HS PHY)
 * ============================================================================ */

USBD_DEVICE_DEFINE(nb_usbd, DEVICE_DT_GET(DT_NODELABEL(zephyr_udc0)),
		   NB_USB_VID, NB_USB_PID);

USBD_DESC_LANG_DEFINE(nb_lang);
USBD_DESC_MANUFACTURER_DEFINE(nb_mfr, "NearlyBench Open Hardware");
USBD_DESC_PRODUCT_DEFINE(nb_product, "NearlyBench USB Instrument");
USBD_DESC_SERIAL_NUMBER_DEFINE(nb_sn);

USBD_DESC_CONFIG_DEFINE(nb_fs_cfg_desc, "NearlyBench FS Composite");
USBD_DESC_CONFIG_DEFINE(nb_hs_cfg_desc, "NearlyBench HS Composite (480Mbps)");

USBD_CONFIGURATION_DEFINE(nb_fs_config, USB_SCD_SELF_POWERED, 50, &nb_fs_cfg_desc);
USBD_CONFIGURATION_DEFINE(nb_hs_config, USB_SCD_SELF_POWERED, 50, &nb_hs_cfg_desc);

static void nb_usb_msg_cb(struct usbd_context *const ctx,
			  const struct usbd_msg *const msg)
{
	LOG_INF("USBD event: %s", usbd_msg_type_string(msg->type));

	if (usbd_can_detect_vbus(ctx)) {
		if (msg->type == USBD_MSG_VBUS_READY) {
			(void)usbd_enable(ctx);
		} else if (msg->type == USBD_MSG_VBUS_REMOVED) {
			(void)usbd_disable(ctx);
		}
	}
}

/* Register nb_webusb explicitly first (Interface 0), then all remaining classes (2x CDC-ACM) */
static const char *const nb_usbd_blocklist[] = {
	"nb_webusb",
	"dfu_dfu",
	NULL,
};

#if IS_ENABLED(CONFIG_DAP_BACKEND_USB)
DAP_LINK_CONTEXT_DEFINE(nb_dap_ctx, DEVICE_DT_GET_ONE(zephyr_swdp_gpio));
#endif

int nb_usb_composite_init(void)
{
	int err;

#if IS_ENABLED(CONFIG_DAP_BACKEND_USB)
	err = dap_link_init(&nb_dap_ctx);
	if (err) {
		LOG_ERR("dap_link_init failed (%d)", err);
		return err;
	}
	err = dap_link_backend_usb_init(&nb_dap_ctx);
	if (err) {
		LOG_ERR("dap_link_backend_usb_init failed (%d)", err);
		return err;
	}
#endif

	err = usbd_add_descriptor(&nb_usbd, &nb_lang);
	if (err) return err;
	err = usbd_add_descriptor(&nb_usbd, &nb_mfr);
	if (err) return err;
	err = usbd_add_descriptor(&nb_usbd, &nb_product);
	if (err) return err;
	err = usbd_add_descriptor(&nb_usbd, &nb_sn);
	if (err) return err;

	/* Register High-Speed configuration first (480 Mbps EHCI on MCX N947) */
	if (USBD_SUPPORTS_HIGH_SPEED && usbd_caps_speed(&nb_usbd) == USBD_SPEED_HS) {
		err = usbd_add_configuration(&nb_usbd, USBD_SPEED_HS, &nb_hs_config);
		if (err) return err;
		err = usbd_register_class(&nb_usbd, "nb_webusb", USBD_SPEED_HS, 1);
		if (err) return err;
		err = usbd_register_all_classes(&nb_usbd, USBD_SPEED_HS, 1, nb_usbd_blocklist);
		if (err) return err;
		usbd_device_set_code_triple(&nb_usbd, USBD_SPEED_HS,
					    USB_BCC_MISCELLANEOUS, 0x02, 0x01);
		(void)usbd_device_set_bcd_usb(&nb_usbd, USBD_SPEED_HS, 0x0201);
	}

	/* Full-Speed fallback configuration */
	err = usbd_add_configuration(&nb_usbd, USBD_SPEED_FS, &nb_fs_config);
	if (err) return err;
	err = usbd_register_class(&nb_usbd, "nb_webusb", USBD_SPEED_FS, 1);
	if (err) return err;
	err = usbd_register_all_classes(&nb_usbd, USBD_SPEED_FS, 1, nb_usbd_blocklist);
	if (err) return err;
	usbd_device_set_code_triple(&nb_usbd, USBD_SPEED_FS,
				    USB_BCC_MISCELLANEOUS, 0x02, 0x01);
	(void)usbd_device_set_bcd_usb(&nb_usbd, USBD_SPEED_FS, 0x0201);

	/* BOS descriptors for WebUSB + Windows zero-driver WinUSB */
	err = usbd_add_descriptor(&nb_usbd, &nb_desc_usbext);
	if (err) return err;
	err = usbd_add_descriptor(&nb_usbd, &nb_desc_msosv2);
	if (err) return err;
	err = usbd_add_descriptor(&nb_usbd, &nb_desc_webusb);
	if (err) return err;

	usbd_self_powered(&nb_usbd, true);
	err = usbd_msg_register_cb(&nb_usbd, nb_usb_msg_cb);
	if (err) return err;

	err = usbd_init(&nb_usbd);
	if (err) {
		LOG_ERR("usbd_init failed (%d)", err);
		return err;
	}

	if (!usbd_can_detect_vbus(&nb_usbd)) {
		err = usbd_enable(&nb_usbd);
		if (err) {
			LOG_ERR("usbd_enable failed (%d)", err);
			return err;
		}
	}

	LOG_INF("NearlyBench USB-next composite ready (WebUSB Bulk + 2x CDC-ACM + CMSIS-DAP v2)");
	return 0;
}

bool nb_usb_webusb_is_ready(void)
{
	return atomic_test_bit(&webusb_priv.state, NB_WEBUSB_FLAG_ENABLED);
}

size_t nb_usb_webusb_read(uint8_t *dst, size_t max_len, k_timeout_t timeout)
{
	uint32_t n = ring_buf_get(&g_webusb_rx_rb, dst, (uint32_t)max_len);
	if (n > 0) {
		return n;
	}
	if (k_sem_take(&g_webusb_rx_sem, timeout) != 0) {
		return 0;
	}
	return ring_buf_get(&g_webusb_rx_rb, dst, (uint32_t)max_len);
}

int nb_usb_webusb_write(const uint8_t *src, size_t len)
{
	if (g_webusb_c_data == NULL || !nb_usb_webusb_is_ready()) {
		return -ENOTCONN;
	}

	k_mutex_lock(&g_webusb_tx_lock, K_FOREVER);
	const size_t mps = webusb_get_mps(g_webusb_c_data);
	size_t sent = 0;
	int ret = 0;

	while (sent < len) {
		size_t chunk = MIN(len - sent, mps);
		struct net_buf *buf =
			usbd_ep_buf_alloc(g_webusb_c_data,
					  webusb_get_bulk_in(g_webusb_c_data),
					  chunk);
		if (buf == NULL) {
			ret = -ENOMEM;
			break;
		}
		net_buf_add_mem(buf, src + sent, chunk);
		atomic_set_bit(&webusb_priv.state, NB_WEBUSB_FLAG_IN_ENGAGED);
		k_sem_reset(&g_webusb_tx_done);

		ret = usbd_ep_enqueue(g_webusb_c_data, buf);
		if (ret != 0) {
			atomic_clear_bit(&webusb_priv.state, NB_WEBUSB_FLAG_IN_ENGAGED);
			net_buf_unref(buf);
			break;
		}
		if (k_sem_take(&g_webusb_tx_done, K_MSEC(500)) != 0) {
			ret = -ETIMEDOUT;
			break;
		}
		sent += chunk;
	}

	k_mutex_unlock(&g_webusb_tx_lock);
	return ret;
}
