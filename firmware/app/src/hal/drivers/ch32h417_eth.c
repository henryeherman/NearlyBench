/*
 * Copyright 2026 NearlyBench Contributors
 * SPDX-License-Identifier: Apache-2.0
 *
 * WCH CH32H417QEU6 Integrated 10/100M Ethernet MAC + Internal PHY Zephyr Driver.
 * Verified against MuseLab nanoCH32H417 (on-board HR911105A MagJack J11, PF0/PF2 LEDs)
 * and official openwch/ch32h417 eth_driver_100M.c.
 *
 * DMA descriptors & TX/RX frame buffers live in DMA-accessible shared SRAM
 * (0x20160000..0x20167FFF) rather than CPU-local V5F DTCM (0x200C0400).
 */

#include "hal/drivers/ch32h417_eth.h"

#include <errno.h>
#include <string.h>

#include <zephyr/irq.h>
#include <zephyr/kernel.h>
#include <zephyr/net/ethernet.h>
#include <zephyr/net/net_if.h>
#include <zephyr/net/net_ip.h>
#include <zephyr/net/net_pkt.h>
#if IS_ENABLED(CONFIG_DNS_SD)
#include <zephyr/net/dns_sd.h>
#endif

#include <hal_ch32fun.h>

#define NB_ETH_PHY_ADDR          1U
#define NB_ETH_RXBUF_NB          4U
#define NB_ETH_TXBUF_NB          4U
#define NB_ETH_BUF_SIZE          1536U  /* 32-byte aligned, >= 1518+CRC */
#define NB_ETH_IRQ_NUM           110U   /* ETH_IRQn on CH32H417 */

/* PHY registers (internal 10/100M PHY on CH32H417) */
#define NB_PHY_BCR               0x00U
#define NB_PHY_BSR               0x01U
#define NB_PHY_ANLPAR            0x05U
#define NB_PHY_ANER              0x06U
#define NB_PHY_INTERRUPT_MASK    0x13U  /* Page 7 */
#define NB_PHY_CONTROL1          0x19U  /* Page 0 */
#define NB_PHY_STATUS            0x1AU  /* Page 0 */
#define NB_PHY_INTERRUPT_IND     0x1EU  /* Page 0 */
#define NB_PHY_PAG_SEL           0x1FU

#define NB_PHY_BCR_RESET         0x8000U
#define NB_PHY_BCR_AUTONEG       0x1000U
#define NB_PHY_BSR_LINK          0x0004U
#define NB_PHY_BSR_AUTONEG_DONE  0x0020U
#define NB_PHY_STAT_100M         (1U << 3)
#define NB_PHY_STAT_FULL_DUPLEX  (1U << 1)

/* Factory pre-programmed globally-unique MAC in CH32H417 ROM */
#define NB_ROM_MAC_BASE          0x1FFFF7E8UL

/* DMA-accessible shared HB/AXI SRAM layout (32-byte aligned) */
typedef struct {
	volatile uint32_t status;
	volatile uint32_t ctrl_buf_size;
	volatile uint32_t buf1_addr;
	volatile uint32_t next_desc_addr;
} nb_eth_dma_desc_t;

static nb_eth_dma_desc_t *const g_rx_desc_tab = (nb_eth_dma_desc_t *)0x20160000UL;
static nb_eth_dma_desc_t *const g_tx_desc_tab = (nb_eth_dma_desc_t *)0x20160100UL;
static uint8_t *const g_rx_buf_pool = (uint8_t *)0x20160400UL;  /* 4 * 1536 = 6144 B */
static uint8_t *const g_tx_buf_pool = (uint8_t *)0x20162000UL;  /* 4 * 1536 = 6144 B */

struct nb_eth_data {
	struct net_if *iface;
	struct k_sem rx_sem;
	struct k_mutex tx_lock;
	struct k_thread rx_thread;
	K_KERNEL_STACK_MEMBER(rx_stack, 2048);

	nb_eth_dma_desc_t *rx_cur;
	nb_eth_dma_desc_t *tx_cur;

	nb_eth_ch32h417_info_t info;
	bool mac_started;
	uint8_t pn_step;
	int64_t pn_deadline_ms;
};

static struct nb_eth_data g_eth;

static uint16_t eth_phy_read(uint16_t reg)
{
	uint32_t tmpreg = ETH->MACMIIAR & 0x0000001CU;  /* preserve CR[2:0] bits only */
	tmpreg |= (((uint32_t)NB_ETH_PHY_ADDR << 11) & ETH_MACMIIAR_PA);
	tmpreg |= (((uint32_t)reg << 6) & ETH_MACMIIAR_MR);
	tmpreg &= ~ETH_MACMIIAR_MW;
	tmpreg |= ETH_MACMIIAR_MB;
	ETH->MACMIIAR = tmpreg;

	for (uint32_t t = 0; t < 200000U; ++t) {
		if ((ETH->MACMIIAR & ETH_MACMIIAR_MB) == 0U) {
			return (uint16_t)(ETH->MACMIIDR & 0xFFFFU);
		}
	}
	return 0U;
}

static void eth_phy_write(uint16_t reg, uint16_t val)
{
	uint32_t tmpreg = ETH->MACMIIAR & 0x0000001CU;  /* preserve CR[2:0] bits only */
	tmpreg |= (((uint32_t)NB_ETH_PHY_ADDR << 11) & ETH_MACMIIAR_PA);
	tmpreg |= (((uint32_t)reg << 6) & ETH_MACMIIAR_MR);
	tmpreg |= ETH_MACMIIAR_MW | ETH_MACMIIAR_MB;
	ETH->MACMIIDR = val;
	ETH->MACMIIAR = tmpreg;

	for (uint32_t t = 0; t < 200000U; ++t) {
		if ((ETH->MACMIIAR & ETH_MACMIIAR_MB) == 0U) {
			break;
		}
	}
}

static void eth_phy_para_cfg(void)
{
	/* Mandatory WCH CH32H417 internal 100M PHY analog calibration sequence on link-up */
	volatile uint32_t *const phy_cal = (volatile uint32_t *)0x4002A00CUL;
	*phy_cal = 0xFFFFFU;
	*phy_cal = 0xFFFFFU;
	*phy_cal = 0xFFFFFU;
	*phy_cal = 0xC2000U;
}

static void eth_read_factory_mac(uint8_t mac[6])
{
	const volatile uint8_t *rom = (const volatile uint8_t *)(NB_ROM_MAC_BASE + 5U);
	bool all_zero = true;
	bool all_ff = true;

	for (int i = 0; i < 6; ++i) {
		mac[i] = *rom--;
		if (mac[i] != 0x00U) {
			all_zero = false;
		}
		if (mac[i] != 0xFFU) {
			all_ff = false;
		}
	}
	if (all_zero || all_ff) {
		/* Deterministic locally-administered fallback MAC ("NB-H417") */
		mac[0] = 0x02U;
		mac[1] = 0x4EU;
		mac[2] = 0x42U;
		mac[3] = 0x48U;
		mac[4] = 0x34U;
		mac[5] = 0x17U;
	}
	/* Ensure unicast bit (LSB of byte 0) is clear */
	mac[0] &= ~0x01U;
}

static void eth_configure_leds(void)
{
	/* nanoCH32H417 J11 HR911105A: PF0 = Link LED (AF10), PF2 = Activity LED (AF10) */
	RCC->HB2PCENR |= RCC_AFIOEN | (1U << 7);  /* AFIO + IOPF */

	/* PF0 (pin 0) and PF2 (pin 2) -> AF10 in AFIO->GPIOF_AFLR */
	uint32_t aflr = AFIO->GPIOF_AFLR;
	aflr &= ~((0xFU << (0U * 4U)) | (0xFU << (2U * 4U)));
	aflr |= ((10U << (0U * 4U)) | (10U << (2U * 4U)));
	AFIO->GPIOF_AFLR = aflr;

	/* GPIOF PF0 & PF2 -> AF Push-Pull, max speed */
	uint32_t cfglr = GPIOF->CFGLR;
	cfglr &= ~((0xFU << (0U * 4U)) | (0xFU << (2U * 4U)));
	cfglr |= ((0xBU << (0U * 4U)) | (0xBU << (2U * 4U)));  /* 50MHz AF_PP */
	GPIOF->CFGLR = cfglr;

	/* Enable PHY hardware LED drive on Page 7 reg 0x13 bit 9 */
	eth_phy_write(NB_PHY_PAG_SEL, 0x07U);
	uint16_t reg = eth_phy_read(NB_PHY_INTERRUPT_MASK);
	reg |= (1U << 9) | (1U << 13);  /* LED enable + Link change IRQ */
	eth_phy_write(NB_PHY_INTERRUPT_MASK, reg);
	eth_phy_write(NB_PHY_PAG_SEL, 0x00U);
	(void)eth_phy_read(NB_PHY_INTERRUPT_IND);
}

static void eth_init_descriptors(void)
{
	memset((void *)g_rx_desc_tab, 0, NB_ETH_RXBUF_NB * sizeof(nb_eth_dma_desc_t));
	memset((void *)g_tx_desc_tab, 0, NB_ETH_TXBUF_NB * sizeof(nb_eth_dma_desc_t));

	for (uint32_t i = 0; i < NB_ETH_TXBUF_NB; ++i) {
		g_tx_desc_tab[i].status = ETH_DMATxDesc_TCH | ETH_DMATxDesc_IC;
		g_tx_desc_tab[i].ctrl_buf_size = 0;
		g_tx_desc_tab[i].buf1_addr = (uint32_t)(g_tx_buf_pool + i * NB_ETH_BUF_SIZE);
		g_tx_desc_tab[i].next_desc_addr =
			(uint32_t)&g_tx_desc_tab[(i + 1U) % NB_ETH_TXBUF_NB];
	}

	for (uint32_t i = 0; i < NB_ETH_RXBUF_NB; ++i) {
		g_rx_desc_tab[i].status = ETH_DMARxDesc_OWN;
		g_rx_desc_tab[i].ctrl_buf_size = ETH_DMARxDesc_RCH | NB_ETH_BUF_SIZE;
		g_rx_desc_tab[i].buf1_addr = (uint32_t)(g_rx_buf_pool + i * NB_ETH_BUF_SIZE);
		g_rx_desc_tab[i].next_desc_addr =
			(uint32_t)&g_rx_desc_tab[(i + 1U) % NB_ETH_RXBUF_NB];
	}

	g_eth.tx_cur = &g_tx_desc_tab[0];
	g_eth.rx_cur = &g_rx_desc_tab[0];

	__asm__ volatile("fence rw, rw" ::: "memory");

	ETH->DMATDLAR = (uint32_t)g_tx_desc_tab;
	ETH->DMARDLAR = (uint32_t)g_rx_desc_tab;
}

static void eth_start_mac_dma(void)
{
	ETH->MACCR |= ETH_MACCR_TE;
	ETH->DMAOMR |= ETH_DMAOMR_FTF;
	for (uint32_t t = 0; t < 100000U && (ETH->DMAOMR & ETH_DMAOMR_FTF); ++t) {
	}
	ETH->MACCR |= ETH_MACCR_RE;
	ETH->DMAOMR |= ETH_DMAOMR_ST | ETH_DMAOMR_SR;
	g_eth.mac_started = true;
}

static void eth_poll_phy_link(void)
{
	eth_phy_write(NB_PHY_PAG_SEL, 0x00U);
	/* BSR link bit is latch-low; read twice for live state */
	(void)eth_phy_read(NB_PHY_BSR);
	uint16_t bsr = eth_phy_read(NB_PHY_BSR);
	uint16_t bcr = eth_phy_read(NB_PHY_BCR);
	uint16_t anlpar = eth_phy_read(NB_PHY_ANLPAR);

	bool linked = (bsr & NB_PHY_BSR_LINK) != 0U;
	if (linked && (bcr & NB_PHY_BCR_AUTONEG) && anlpar != 0U &&
	    !(bsr & NB_PHY_BSR_AUTONEG_DONE)) {
		linked = false;
	}

	if (linked && !g_eth.info.link_up) {
		eth_phy_para_cfg();
		eth_phy_write(NB_PHY_PAG_SEL, 0x00U);
		uint16_t pstat = eth_phy_read(NB_PHY_STATUS);
		bool is_100m = (pstat & NB_PHY_STAT_100M) != 0U;
		bool is_fd = (pstat & NB_PHY_STAT_FULL_DUPLEX) != 0U;

		uint32_t maccr = ETH->MACCR;
		maccr &= ~(3U << 14);
		if (is_100m) {
			maccr |= ETH_MACCR_FES;
		}
		if (is_fd) {
			maccr |= ETH_MACCR_DM;
		} else {
			maccr &= ~ETH_MACCR_DM;
		}
		ETH->MACCR = maccr;

		eth_start_mac_dma();

		g_eth.info.link_up = true;
		g_eth.info.speed_mbps = is_100m ? 100U : 10U;
		g_eth.info.full_duplex = is_fd;
		g_eth.pn_step = 0;

		if (g_eth.iface != NULL) {
			net_eth_carrier_on(g_eth.iface);
		}
	} else if (!linked && g_eth.info.link_up) {
		g_eth.info.link_up = false;
		g_eth.info.speed_mbps = 0U;
		if (g_eth.iface != NULL) {
			net_eth_carrier_off(g_eth.iface);
		}
	} else if (!linked) {
		/* WCH PN polarity auto-recovery when link is down */
		uint16_t pstat = eth_phy_read(NB_PHY_STATUS);
		int64_t now = k_uptime_get();
		if (pstat & (1U << 4)) {
			if (g_eth.pn_step == 0U) {
				g_eth.pn_step = 1U;
				g_eth.pn_deadline_ms = now + 300;
			} else if (now >= g_eth.pn_deadline_ms) {
				g_eth.pn_step = 0U;
				uint16_t aner = eth_phy_read(NB_PHY_ANER);
				if ((aner & 1U) == 0U) {
					uint16_t c1 = eth_phy_read(NB_PHY_CONTROL1);
					eth_phy_write(NB_PHY_CONTROL1, c1 | 1U);
				}
			}
		} else {
			g_eth.pn_step = 0U;
		}
	}

	/* Clear any pending PHY interrupt */
	(void)eth_phy_read(NB_PHY_INTERRUPT_IND);
}

static void eth_drain_rx(void)
{
	while (true) {
		__asm__ volatile("fence rw, rw" ::: "memory");
		nb_eth_dma_desc_t *desc = g_eth.rx_cur;
		uint32_t st = desc->status;
		if ((st & ETH_DMARxDesc_OWN) != 0U) {
			break;
		}

		bool good = !(st & ETH_DMARxDesc_ES) &&
			    (st & ETH_DMARxDesc_FS) &&
			    (st & ETH_DMARxDesc_LS);
		uint32_t flen = (st & ETH_DMARxDesc_FL) >> 16;

		if (good && flen > 4U && flen <= NB_ETH_BUF_SIZE && g_eth.iface != NULL) {
			uint32_t payload_len = flen - 4U; /* strip 4-byte Ethernet FCS */
			struct net_pkt *pkt = net_pkt_rx_alloc_with_buffer(
				g_eth.iface, payload_len, NET_AF_UNSPEC, 0, K_MSEC(50));
			if (pkt != NULL) {
				if (net_pkt_write(pkt, (const void *)desc->buf1_addr,
						  payload_len) == 0) {
					if (net_recv_data(g_eth.iface, pkt) < 0) {
						net_pkt_unref(pkt);
						g_eth.info.rx_errors++;
					} else {
						g_eth.info.rx_packets++;
					}
				} else {
					net_pkt_unref(pkt);
					g_eth.info.rx_errors++;
				}
			} else {
				g_eth.info.rx_errors++;
			}
		} else if (!good) {
			g_eth.info.rx_errors++;
		}

		desc->status = ETH_DMARxDesc_OWN;
		g_eth.rx_cur = (nb_eth_dma_desc_t *)desc->next_desc_addr;
		__asm__ volatile("fence rw, rw" ::: "memory");

		if (ETH->DMASR & ETH_DMASR_RBUS) {
			ETH->DMASR = ETH_DMASR_RBUS;
			ETH->DMARPDR = 0U;
		}
	}
}

static void eth_h417_isr(const void *arg)
{
	ARG_UNUSED(arg);
	uint32_t st = ETH->DMASR;

	if (st & ETH_DMASR_RBUS) {
		ETH->DMASR = ETH_DMASR_RBUS;
	}
	if (st & (1U << 15)) {  /* AIS */
		ETH->DMASR = (1U << 15);
	}
	if (st & (1U << 16)) {  /* NIS */
		if (st & (1U << 6)) {  /* R */
			ETH->DMASR = (1U << 6);
			k_sem_give(&g_eth.rx_sem);
		}
		if (st & (1U << 0)) {  /* T */
			ETH->DMASR = (1U << 0);
		}
		if (st & ETH_DMA_IT_PHYSR) {
			ETH->DMASR = ETH_DMA_IT_PHYSR;
			k_sem_give(&g_eth.rx_sem);
		}
		ETH->DMASR = (1U << 16);
	}
}

static void eth_h417_rx_thread(void *p1, void *p2, void *p3)
{
	ARG_UNUSED(p1);
	ARG_UNUSED(p2);
	ARG_UNUSED(p3);

	int64_t next_phy_ms = 0;

	while (true) {
		(void)k_sem_take(&g_eth.rx_sem, K_MSEC(50));
		eth_drain_rx();

		int64_t now = k_uptime_get();
		if (now >= next_phy_ms) {
			next_phy_ms = now + (g_eth.info.link_up ? 500 : 100);
			eth_poll_phy_link();
		}
	}
}

static int eth_h417_tx(const struct device *dev, struct net_pkt *pkt)
{
	ARG_UNUSED(dev);

	if (!g_eth.info.link_up || !g_eth.mac_started) {
		return -ENETDOWN;
	}

	size_t len = net_pkt_get_len(pkt);
	if (len == 0U || len > NB_ETH_BUF_SIZE) {
		return -EINVAL;
	}

	k_mutex_lock(&g_eth.tx_lock, K_FOREVER);

	nb_eth_dma_desc_t *desc = g_eth.tx_cur;
	/* Wait briefly if TX ring is busy */
	for (uint32_t t = 0; t < 2000U && (desc->status & ETH_DMATxDesc_OWN); ++t) {
		k_busy_wait(10);
	}
	if (desc->status & ETH_DMATxDesc_OWN) {
		k_mutex_unlock(&g_eth.tx_lock);
		return -EBUSY;
	}

	if (net_pkt_read(pkt, (void *)desc->buf1_addr, len) < 0) {
		k_mutex_unlock(&g_eth.tx_lock);
		return -EIO;
	}

	desc->ctrl_buf_size = (uint32_t)(len & ETH_DMATxDesc_TBS1);
	desc->status = ETH_DMATxDesc_TCH | ETH_DMATxDesc_IC |
		       ETH_DMATxDesc_FS | ETH_DMATxDesc_LS | ETH_DMATxDesc_OWN;

	__asm__ volatile("fence rw, rw" ::: "memory");

	ETH->DMASR = ETH_DMASR_TBUS;
	ETH->DMATPDR = 0U;

	g_eth.tx_cur = (nb_eth_dma_desc_t *)desc->next_desc_addr;
	g_eth.info.tx_packets++;

	k_mutex_unlock(&g_eth.tx_lock);
	return 0;
}

static enum ethernet_hw_caps eth_h417_get_caps(const struct device *dev,
					       struct net_if *iface)
{
	ARG_UNUSED(dev);
	ARG_UNUSED(iface);
	return ETHERNET_LINK_10BASE | ETHERNET_LINK_100BASE;
}

static void eth_h417_iface_init(struct net_if *iface)
{
	g_eth.iface = iface;
	ethernet_init(iface);
	net_if_set_link_addr(iface, g_eth.info.mac, sizeof(g_eth.info.mac),
			     NET_LINK_ETHERNET);

	/* Assign deterministic static IPv4 192.168.7.2/24 (gw 192.168.7.1) immediately
	 * so boot never stalls when no Ethernet cable is attached and link-up works
	 * instantaneously on hot-plug. */
	struct net_in_addr addr = {{{192, 168, 7, 2}}};
	struct net_in_addr mask = {{{255, 255, 255, 0}}};
	struct net_in_addr gw = {{{192, 168, 7, 1}}};
	(void)net_if_ipv4_addr_add(iface, &addr, NET_ADDR_MANUAL, 0);
	(void)net_if_ipv4_set_netmask_by_addr(iface, &addr, &mask);
	net_if_ipv4_set_gw(iface, &gw);

	net_if_carrier_off(iface);

	/* Start RX & PHY link monitor thread */
	k_thread_create(&g_eth.rx_thread, g_eth.rx_stack,
			K_KERNEL_STACK_SIZEOF(g_eth.rx_stack),
			eth_h417_rx_thread, NULL, NULL, NULL,
			K_PRIO_COOP(2), 0, K_NO_WAIT);
	k_thread_name_set(&g_eth.rx_thread, "eth_h417_rx");
}

static int eth_h417_init(const struct device *dev)
{
	ARG_UNUSED(dev);

	k_sem_init(&g_eth.rx_sem, 0, K_SEM_MAX_LIMIT);
	k_mutex_init(&g_eth.tx_lock);
	eth_read_factory_mac(g_eth.info.mac);

	/* 1. Enable CH32H417 500 MHz ETH PLL (RCC_ETH_PLLON = bit 26, RDY = bit 27) */
	RCC->CTLR |= (1U << 26);
	for (uint32_t t = 0; t < 2000000U && !(RCC->CTLR & (1U << 27)); ++t) {
	}

	/* 2. Enable Ethernet MAC bus clock (HBPCENR bit 14) */
	RCC->HBPCENR |= (1U << 14);

	/* 3. Wake internal 100M PHY (powerdown=0, rstn=1) */
	ETH->MACPHYCR &= ~(1U << 30);
	ETH->MACPHYCR |= (1U << 31);
	k_busy_wait(100);

	/* 4. Software reset Ethernet DMA */
	ETH->DMABMR |= ETH_DMABMR_SR;
	for (uint32_t t = 0; t < 200000U && (ETH->DMABMR & ETH_DMABMR_SR); ++t) {
		k_busy_wait(5);
	}

	/* 5. Configure SMI clock (Div42) & MAC/DMA registers */
	ETH->MACMIIAR = 0U;  /* ETH_MACMIIAR_CR_Div42 */
	ETH->MACCR = 0U;     /* Watchdog on, Jabber on, IFG 96b, SW checksum */
	/* Accept our unicast MAC + broadcast + multicast (for ARP/mDNS) */
	ETH->MACFFR = (1U << 4);  /* PAM (Pass All Multicast), broadcast enabled (BFD=0) */
	ETH->MACHTHR = 0U;
	ETH->MACHTLR = 0U;
	ETH->MACFCR = 0U;
	ETH->MACVLANTR = 0U;
	ETH->DMAOMR = ETH_DMAOMR_TSF | ETH_DMAOMR_RSF;

	/* Program hardware MAC address */
	ETH->MACA0HR = ((uint32_t)g_eth.info.mac[5] << 8) | g_eth.info.mac[4];
	ETH->MACA0LR = (uint32_t)g_eth.info.mac[0] |
		       ((uint32_t)g_eth.info.mac[1] << 8) |
		       ((uint32_t)g_eth.info.mac[2] << 16) |
		       ((uint32_t)g_eth.info.mac[3] << 24);

	/* Mask MMC counter half-full interrupts */
	ETH->MMCTIMR = (1U << 21);
	ETH->MMCRIMR = (1U << 17) | (1U << 5);

	/* Reset internal PHY & configure J11 RJ45 LEDs (PF0/PF2) */
	eth_phy_write(NB_PHY_BCR, NB_PHY_BCR_RESET);
	k_busy_wait(200);
	eth_configure_leds();

	/* Initialize chained DMA descriptor rings in shared SRAM 0x20160000 */
	eth_init_descriptors();

	/* Enable DMA RX/TX/PHY interrupts */
	ETH->DMAIER = ETH_DMAIER_NISE | ETH_DMAIER_AISE | ETH_DMAIER_RIE |
		      ETH_DMAIER_TIE | ETH_DMAIER_RBUIE | ETH_DMA_IT_PHYSR;

	IRQ_CONNECT(NB_ETH_IRQ_NUM, 0, eth_h417_isr, NULL, 0);
	irq_enable(NB_ETH_IRQ_NUM);

	g_eth.info.initialized = true;
	return 0;
}

void nb_eth_ch32h417_get_info(nb_eth_ch32h417_info_t *out)
{
	if (out != NULL) {
		*out = g_eth.info;
		out->ipv6_ll[0] = '\0';
#if IS_ENABLED(CONFIG_NET_IPV6)
		if (g_eth.iface != NULL) {
			const struct net_in6_addr *ll =
				net_if_ipv6_get_ll(g_eth.iface, NET_ADDR_ANY_STATE);
			if (ll != NULL) {
				(void)net_addr_ntop(NET_AF_INET6, ll, out->ipv6_ll,
						    sizeof(out->ipv6_ll));
			}
		}
#endif
	}
}

#if IS_ENABLED(CONFIG_DNS_SD)
DNS_SD_REGISTER_TCP_SERVICE(nearlybench_rpc, CONFIG_NET_HOSTNAME,
			    "_nearlybench", "local", DNS_SD_EMPTY_TXT,
			    CONFIG_NEARLYBENCH_RPC_TCP_PORT);
#endif

static DEVICE_API(ethernet, eth_h417_api) = {
	.iface_api.init = eth_h417_iface_init,
	.get_capabilities = eth_h417_get_caps,
	.send = eth_h417_tx,
};

ETH_NET_DEVICE_INIT(ch32h417_eth, "eth_ch32h417", eth_h417_init, NULL,
		    &g_eth, NULL, CONFIG_ETH_INIT_PRIORITY, &eth_h417_api,
		    NET_ETH_MTU);
