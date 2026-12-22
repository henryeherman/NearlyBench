// Copyright 2026 NearlyBench Contributors
// SPDX-License-Identifier: Apache-2.0

#include "storage/cal_storage.h"

#include <zephyr/kernel.h>
#include <zephyr/logging/log.h>
#include <zephyr/sys/crc.h>

#if IS_ENABLED(CONFIG_NEARLYBENCH_NVS_CAL)
#include <zephyr/drivers/flash.h>
#include <zephyr/kvss/nvs.h>
#include <zephyr/storage/flash_map.h>
#endif

LOG_MODULE_REGISTER(nb_cal_storage, LOG_LEVEL_INF);

namespace nearlybench::storage {

namespace {

constexpr uint32_t kCalBlobMagic = 0x4E42434Cu;  // "NBCL"
constexpr uint16_t kCalBlobVersion = 1;
constexpr uint16_t kNvsCalRecordId = 1;

struct CalFlashBlob {
  uint32_t magic;
  uint16_t version;
  uint16_t reserved;
  nearlybench_v1_CalibrationData data;
  uint32_t blob_crc32;
};

#if IS_ENABLED(CONFIG_NEARLYBENCH_NVS_CAL)
struct nvs_fs g_nvs;
bool g_nvs_ready = false;
#endif

}  // namespace

uint32_t ComputeCalibrationCrc(const nearlybench_v1_CalibrationData& c) {
  const float fields[13] = {
      c.ch1_offset_v,     c.ch1_gain_corr,   c.ch2_offset_v,
      c.ch2_gain_corr,    c.awg1_offset_v,   c.awg1_gain_corr,
      c.awg2_offset_v,    c.awg2_gain_corr,  c.dmm_v_gain_corr,
      c.dmm_ohm_ref_corr, c.v_plus_gain_corr, c.v_minus_gain_corr,
      c.v_pwr_gain_corr,
  };
  return crc32_ieee(reinterpret_cast<const uint8_t*>(fields), sizeof(fields));
}

void FillDefaultCalibration(nearlybench_v1_CalibrationData* out) {
  *out = nearlybench_v1_CalibrationData_init_zero;
  out->valid = true;
  out->timestamp_ms = static_cast<uint32_t>(k_uptime_get_32());
  out->ch1_gain_corr = 1.0f;
  out->ch2_gain_corr = 1.0f;
  out->awg1_gain_corr = 1.0f;
  out->awg2_gain_corr = 1.0f;
  out->dmm_v_gain_corr = 1.0f;
  out->dmm_ohm_ref_corr = 1.0f;
  out->v_plus_gain_corr = 1.0f;
  out->v_minus_gain_corr = 1.0f;
  out->v_pwr_gain_corr = 1.0f;
  out->crc32 = ComputeCalibrationCrc(*out);
}

bool CalStorageInit() {
#if IS_ENABLED(CONFIG_NEARLYBENCH_NVS_CAL)
#if PARTITION_EXISTS(storage_partition)
  const struct device* flash_dev = PARTITION_DEVICE(storage_partition);
  if (!device_is_ready(flash_dev)) {
    LOG_WRN("NVS storage_partition flash device not ready");
    return false;
  }

  struct flash_pages_info page_info;
  off_t offset = PARTITION_OFFSET(storage_partition);
  int rc = flash_get_page_info_by_offs(flash_dev, offset, &page_info);
  if (rc != 0) {
    LOG_ERR("flash_get_page_info_by_offs failed (%d)", rc);
    return false;
  }

  g_nvs.flash_device = flash_dev;
  g_nvs.offset = offset;
  g_nvs.sector_size = page_info.size;
  // Use 4 sectors (e.g. 16 KB on 4 KB QSPI flash) for wear-leveled calibration records
  g_nvs.sector_count = 4;

  rc = nvs_mount(&g_nvs);
  if (rc != 0) {
    LOG_ERR("nvs_mount failed (%d)", rc);
    return false;
  }

  g_nvs_ready = true;
  LOG_INF("NVS calibration store mounted (%u B x %u sectors @ 0x%lx)",
          static_cast<unsigned>(g_nvs.sector_size),
          static_cast<unsigned>(g_nvs.sector_count),
          static_cast<unsigned long>(g_nvs.offset));
  return true;
#else
  return false;
#endif
#else
  return false;
#endif
}

bool CalStorageLoad(nearlybench_v1_CalibrationData* out) {
#if IS_ENABLED(CONFIG_NEARLYBENCH_NVS_CAL)
  if (!g_nvs_ready) return false;

  CalFlashBlob blob{};
  ssize_t n = nvs_read(&g_nvs, kNvsCalRecordId, &blob, sizeof(blob));
  if (n != static_cast<ssize_t>(sizeof(blob))) {
    LOG_INF("No persisted calibration found in NVS (read=%d)", static_cast<int>(n));
    return false;
  }

  uint32_t expected_blob_crc =
      crc32_ieee(reinterpret_cast<const uint8_t*>(&blob),
                 sizeof(blob) - sizeof(blob.blob_crc32));
  uint32_t expected_data_crc = ComputeCalibrationCrc(blob.data);
  if (blob.magic != kCalBlobMagic || blob.version != kCalBlobVersion ||
      blob.blob_crc32 != expected_blob_crc || blob.data.crc32 != expected_data_crc) {
    LOG_WRN("NVS calibration CRC/magic mismatch; ignoring stale record");
    return false;
  }

  *out = blob.data;
  out->valid = true;
  LOG_INF("Loaded valid calibration from NVS (crc=0x%08x)",
          static_cast<unsigned>(out->crc32));
  return true;
#else
  (void)out;
  return false;
#endif
}

bool CalStorageSave(nearlybench_v1_CalibrationData* cal) {
  cal->valid = true;
  cal->crc32 = ComputeCalibrationCrc(*cal);

#if IS_ENABLED(CONFIG_NEARLYBENCH_NVS_CAL)
  if (!g_nvs_ready) return false;

  CalFlashBlob blob{};
  blob.magic = kCalBlobMagic;
  blob.version = kCalBlobVersion;
  blob.data = *cal;
  blob.blob_crc32 = crc32_ieee(reinterpret_cast<const uint8_t*>(&blob),
                               sizeof(blob) - sizeof(blob.blob_crc32));

  ssize_t n = nvs_write(&g_nvs, kNvsCalRecordId, &blob, sizeof(blob));
  if (n < 0) {
    LOG_ERR("nvs_write calibration failed (%d)", static_cast<int>(n));
    return false;
  }
  LOG_INF("Persisted calibration to NVS (crc=0x%08x)",
          static_cast<unsigned>(cal->crc32));
  return true;
#else
  return false;
#endif
}

}  // namespace nearlybench::storage
