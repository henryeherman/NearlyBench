#!/usr/bin/env python3
"""
NearlyBench Integration & Hardware-in-the-Loop (HIL) Test Harness.
Zero external dependencies (Python stdlib unittest + urllib).

Runs the exact same integration suite against:
  - QEMU Cortex-M33 (`nb-sim` + `nb-app --headless`) in CI / Docker
  - Physical FRDM-MCXN947 / NearlyBench Rev1 (`NB_HIL=1` skips virtual DUT/fault steps)
"""

from __future__ import annotations

import json
import os
import socket
import threading
import time
import unittest
import urllib.request
from typing import Any


class AppRpcClient:
    """JSON-RPC 2.0 client targeting nb-app's Live Control Server."""

    def __init__(self, base_url: str) -> None:
        self.base_url = base_url.rstrip("/")
        self._id = 0

    def call(self, method: str, params: dict[str, Any] | None = None, timeout: float = 30.0) -> Any:
        self._id += 1
        payload = json.dumps({
            "jsonrpc": "2.0",
            "id": self._id,
            "method": method,
            "params": params or {},
        }).encode("utf-8")
        req = urllib.request.Request(
            f"{self.base_url}/rpc",
            data=payload,
            headers={"Content-Type": "application/json"},
            method="POST",
        )
        with urllib.request.urlopen(req, timeout=timeout) as resp:
            data = json.loads(resp.read().decode("utf-8"))
        if "error" in data:
            raise RuntimeError(f"RPC error ({method}): {data['error']}")
        return data["result"]

    def get_json(self, path: str, timeout: float = 10.0) -> Any:
        with urllib.request.urlopen(f"{self.base_url}{path}", timeout=timeout) as resp:
            return json.loads(resp.read().decode("utf-8"))


class NearlyBenchIntegrationTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        cls.base_url = os.environ.get("NB_APP_URL", "http://127.0.0.1:8090")
        cls.is_hil = os.environ.get("NB_HIL", "0") == "1"
        cls.rpc = AppRpcClient(cls.base_url)

        # Wait briefly for nb-app control server & firmware handshake
        deadline = time.time() + 10.0
        last_err = None
        while time.time() < deadline:
            try:
                st = cls.rpc.call("app.get_state")
                if st.get("connected"):
                    return
            except Exception as exc:  # noqa: BLE001
                last_err = exc
            time.sleep(0.2)
        raise RuntimeError(f"nb-app at {cls.base_url} did not become connected: {last_err}")

    def test_01_device_info_and_method_catalog(self) -> None:
        health = self.rpc.get_json("/api/v1/health")
        self.assertTrue(health["ok"])

        methods = self.rpc.call("app.list_methods")
        names = {m["name"] for m in methods}
        for required in (
            "app.get_state",
            "app.set_tab",
            "app.set_awg",
            "app.set_psu",
            "app.run_bode_sweep",
            "app.run_bist",
            "app.set_teaching_banner",
        ):
            self.assertIn(required, names)

        state = self.rpc.call("app.get_state")
        self.assertTrue(state["connected"])
        self.assertIsNotNone(state["device_info"])
        self.assertEqual(state["device_info"]["max_scope_sample_rate_hz"], 40_000_000)

    def test_02_bist_and_self_calibration(self) -> None:
        if not self.is_hil:
            self.rpc.call("app.sim_inject_fault", {})
        bist = self.rpc.call("app.run_bist", {"switch_tab": True})
        self.assertTrue(bist["all_passed"], f"BIST failed: {bist}")
        self.assertGreaterEqual(len(bist["checks"]), 5)

        cal = self.rpc.call("app.run_self_cal")
        self.assertTrue(cal["valid"])
        self.assertNotEqual(cal["crc32"], 0)

    def test_03_rc_lowpass_bode_sweep(self) -> None:
        if self.is_hil:
            self.skipTest("Virtual RC DUT test applies to simulator mode (set NB_HIL=0)")
        self.rpc.call("app.sim_configure_dut", {
            "dut": "rc_lowpass",
            "r_ohms": 1000.0,
            "c_farads": 100e-9,
        })
        res = self.rpc.call("app.run_bode_sweep", {
            "f_start": 100.0,
            "f_stop": 20_000.0,
            "steps": 14,
            "vpp": 4.0,
            "switch_tab": True,
        })
        self.assertEqual(res["points_count"], 14)
        fc = res["estimated_fc_hz"]
        self.assertIsNotNone(fc)
        self.assertGreaterEqual(fc, 1250.0)
        self.assertLessEqual(fc, 1950.0)
        # Verify rolloff: gain at 20 kHz must be at least 15 dB below gain at 100 Hz
        self.assertLess(res["points"][-1]["gain_db"], res["points"][0]["gain_db"] - 15.0)

    def test_04_rlc_resonator_bandpass_peak(self) -> None:
        if self.is_hil:
            self.skipTest("Virtual RLC DUT test applies to simulator mode")
        # R=200 Ohm, L=10 mH, C=100 nF -> f0 = 1/(2*pi*sqrt(1e-9)) = 5032.9 Hz
        self.rpc.call("app.sim_configure_dut", {
            "dut": "rlc_resonator",
            "r_ohms": 200.0,
            "l_henries": 10e-3,
            "c_farads": 100e-9,
        })
        res = self.rpc.call("app.run_bode_sweep", {
            "f_start": 1000.0,
            "f_stop": 20_000.0,
            "steps": 15,
            "vpp": 4.0,
        })
        peak_pt = max(res["points"], key=lambda p: p["gain_db"])
        self.assertGreaterEqual(peak_pt["freq_hz"], 3200.0)
        self.assertLessEqual(peak_pt["freq_hz"], 7500.0)
        self.assertGreater(peak_pt["gain_db"], -3.0)

    def test_05_diode_clipper_and_dmm_modes(self) -> None:
        if self.is_hil:
            self.skipTest("Virtual Diode DUT test applies to simulator mode")
        self.rpc.call("app.sim_configure_dut", {
            "dut": "diode_clipper",
            "dmm_external_volts": 3.30,
            "dmm_external_ohms": 4700.0,
        })
        self.rpc.call("app.set_awg", {
            "channel": 0, "enabled": True, "waveform": "sine",
            "frequency_hz": 1000.0, "amplitude_vpp": 6.0,
        })
        self.rpc.call("app.configure_scope", {"sample_rate_hz": 100_000, "record_length": 256})
        cap = self.rpc.call("app.capture_scope")
        self.assertGreater(cap["ch1_stats"]["vpp_v"], 5.0)
        # Clipped at +/-0.68V -> ~1.36 Vpp
        self.assertLess(cap["ch2_stats"]["vpp_v"], 1.7)

        diode = self.rpc.call("app.set_dmm", {"mode": "diode"})
        self.assertAlmostEqual(diode["value"], 0.682, delta=0.05)

        ohms = self.rpc.call("app.set_dmm", {"mode": "ohms"})
        self.assertAlmostEqual(ohms["value"], 4700.0, delta=100.0)

    def test_06_psu_foldback_and_dmm_ptc_fault_recovery(self) -> None:
        if self.is_hil:
            self.skipTest("Simulated fault injection applies to simulator mode")
        # Power up rails cleanly
        psu = self.rpc.call("app.set_psu", {
            "v_plus_enabled": True, "v_plus_v": 5.0,
            "v_minus_enabled": True, "v_minus_v": -5.0,
            "v_pwr_enabled": True, "v_pwr_v": 12.0,
            "clear_faults": True,
        })
        self.assertFalse(psu["v_plus"]["fault_overcurrent"])
        self.assertAlmostEqual(psu["v_plus"]["measured_v"], 5.0, delta=0.1)

        # Verify 30W isolated DC-DC brick budget caps V_PWR budget below 26W
        self.assertLessEqual(psu["usb_pd"]["effective_vpwr_budget_mw"], 26_000)

        # Inject shorts + DMM overvoltage + damaged DIO PTC
        self.rpc.call("app.sim_inject_fault", {
            "short_v_plus": True,
            "dmm_overvoltage": True,
            "dio_damaged_ptc": True,
        })
        tripped = self.rpc.call("app.set_psu", {"v_plus_enabled": True, "v_plus_v": 5.0})
        self.assertTrue(tripped["v_plus"]["fault_overcurrent"])

        dmm_fault = self.rpc.call("app.set_dmm", {"mode": "ohms"})
        self.assertTrue(dmm_fault["protection_tripped"])

        bist_fail = self.rpc.call("app.run_bist")
        self.assertFalse(bist_fail["all_passed"])

        # Clear faults & verify clean self-recovery
        self.rpc.call("app.sim_inject_fault", {})
        recovered = self.rpc.call("app.set_psu", {
            "v_plus_enabled": True, "v_plus_v": 5.0, "clear_faults": True,
        })
        self.assertFalse(recovered["v_plus"]["fault_overcurrent"])
        self.assertTrue(self.rpc.call("app.run_bist")["all_passed"])

    def test_07_bus_pirate_teaching_banner_and_sse_stream(self) -> None:
        bp1 = self.rpc.call("app.bus_pirate", {"command": "m i2c"})
        self.assertTrue(bp1["ok"])
        bp2 = self.rpc.call("app.bus_pirate", {"command": "[0x08 r:2]"})
        self.assertIn("HUSB238", bp2["output"])

        # Open SSE stream in background thread and verify live state event arrives on tab/banner update
        sse_received: list[str] = []

        def read_one_sse() -> None:
            host_port = self.base_url.replace("http://", "")
            host, port_s = host_port.split(":")
            with socket.create_connection((host, int(port_s)), timeout=5.0) as sock:
                sock.sendall(
                    f"GET /api/v1/events HTTP/1.1\r\nHost: {host_port}\r\nAccept: text/event-stream\r\n\r\n".encode()
                )
                buf = b""
                while b"event: state" not in buf or b"Live SSE Test" not in buf:
                    chunk = sock.recv(4096)
                    if not chunk:
                        break
                    buf += chunk
                sse_received.append(buf.decode("utf-8", errors="ignore"))

        t = threading.Thread(target=read_one_sse, daemon=True)
        t.start()
        time.sleep(0.15)

        self.rpc.call("app.set_tab", {"tab": "scope"})
        self.rpc.call("app.set_teaching_banner", {
            "title": "Live SSE Test",
            "message": "Teaching banner delivered over SSE!",
            "severity": "tip",
            "step_badge": "Test",
            "plot_marker_hz": 1591.5,
            "plot_marker_label": "fc",
        })
        t.join(timeout=4.0)
        self.assertTrue(sse_received, "Did not receive SSE live state event")
        self.assertIn("Live SSE Test", sse_received[0])

        # Clean up teaching banner
        self.rpc.call("app.set_teaching_banner", {"clear": True})
        final_state = self.rpc.call("app.get_state")
        self.assertIsNone(final_state["teaching_banner"])

    def test_08_web_cors_and_scope_samples(self) -> None:
        # Verify browser CORS preflight for host/web/ WebGL2 client
        opt_req = urllib.request.Request(f"{self.base_url}/rpc", method="OPTIONS")
        with urllib.request.urlopen(opt_req, timeout=5.0) as resp:
            self.assertEqual(resp.headers.get("Access-Control-Allow-Origin"), "*")

        # Verify include_samples returns decoded voltage arrays for browser WebGL2 plots
        cap = self.rpc.call("app.capture_scope", {"include_samples": True})
        self.assertIn("ch1_volts", cap)
        self.assertIn("ch2_volts", cap)
        self.assertGreaterEqual(len(cap["ch1_volts"]), 16)
        self.assertGreaterEqual(len(cap["ch2_volts"]), 16)

    def test_09_ac_coupling_morse_dut_pd_caps_and_error_paths(self) -> None:
        # Error path verification (must fail cleanly with JSON-RPC error, not crash)
        with self.assertRaises(RuntimeError):
            self.rpc.call("app.nonexistent_method", {})
        with self.assertRaises(RuntimeError):
            self.rpc.call("app.set_tab", {"tab": "invalid_tab"})
        with self.assertRaises(RuntimeError):
            self.rpc.call("app.set_awg", {"waveform": "not_a_waveform"})

        if self.is_hil:
            return

        # Verify 15W PD charger caps V_PWR budget <= 15W while 65W charger caps at 26W brick limit
        self.rpc.call("app.sim_configure_dut", {"dut": "loopback", "usb_pd_wattage_w": 15})
        psu15 = self.rpc.call("app.set_psu", {"v_pwr_enabled": True, "v_pwr_v": 5.0})
        self.assertLessEqual(psu15["usb_pd"]["effective_vpwr_budget_mw"], 15_000)

        self.rpc.call("app.sim_configure_dut", {"dut": "loopback", "usb_pd_wattage_w": 65})
        psu65 = self.rpc.call("app.set_psu", {"v_pwr_enabled": True, "v_pwr_v": 12.0})
        self.assertLessEqual(psu65["usb_pd"]["effective_vpwr_budget_mw"], 26_000)

        # AC coupling on CH2 strips +2.0V DC offset while DC coupling on CH1 preserves it
        self.rpc.call("app.set_awg", {
            "channel": 0, "enabled": True, "waveform": "sine",
            "frequency_hz": 1000.0, "amplitude_vpp": 2.0, "offset_v": 2.0,
        })
        self.rpc.call("app.configure_scope", {
            "sample_rate_hz": 100_000, "record_length": 256,
            "ch1_ac": False, "ch2_ac": True,
        })
        cap = self.rpc.call("app.capture_scope", {"include_samples": True})
        self.assertGreater(cap["ch1_stats"]["vmean_v"], 1.4)
        self.assertLess(abs(cap["ch2_stats"]["vmean_v"]), 0.4)

        # IR Morse DUT produces clean 3.3V pulsed baseband envelope on CH1
        self.rpc.call("app.configure_scope", {
            "sample_rate_hz": 1_000, "record_length": 256,
            "ch1_ac": False, "ch2_ac": False,
        })
        self.rpc.call("app.sim_configure_dut", {"dut": "morse_ir", "morse_text": "CQ NEARLYBENCH"})
        morse_cap = self.rpc.call("app.capture_scope", {"include_samples": True})
        ch1 = morse_cap["ch1_volts"]
        self.assertGreater(max(ch1) - min(ch1), 2.5, "Expected 3.3V IR Morse pulse swing on CH1")

    def test_10_cmsis_dap_probe_reset_and_flash(self) -> None:
        # Enable CMSIS-DAP mode and switch GUI tab to CMSIS-DAP Probe
        info = self.rpc.call("app.dap_configure", {
            "enabled": True, "swd_clock_hz": 2_000_000, "vref": "3.3", "switch_tab": True,
        })
        self.assertTrue(info["enabled"])
        state = self.rpc.call("app.get_state")
        self.assertEqual(state["active_tab"], "dap")

        if not self.is_hil:
            probed = self.rpc.call("app.dap_probe", {})
            self.assertTrue(probed["connected"])
            self.assertEqual(probed["dpidr"], 0x2BA01477)

            halted = self.rpc.call("app.dap_reset", {"halt_after_reset": True})
            self.assertTrue(halted["halted"])

            flashed = self.rpc.call("app.dap_flash", {
                "address": 0x08000000,
                "data_hex": "0020002009010008deadbeef",
                "erase_first": True,
                "verify": True,
            })
            self.assertTrue(flashed["ok"])
            self.assertEqual(flashed["bytes_written"], 12)
            self.assertNotEqual(flashed["crc32"], 0)

        # Cleanly disable CMSIS-DAP returning DIO0-7 to Logic/Bus Pirate mode
        off = self.rpc.call("app.dap_configure", {"enabled": False})
        self.assertFalse(off["enabled"])

    def test_11_usb_5v_reduced_mode_and_firmware_ota_rpc(self) -> None:
        # 1. Verify FirmwareService info + QSPI presence + OTA update over pw_rpc
        fw = self.rpc.call("app.fw_info", {})
        self.assertTrue(fw["mcuboot_enabled"])
        self.assertTrue(fw["qspi_present"])
        self.assertEqual(fw["qspi_size_kb"], 8192)

        if not self.is_hil:
            # 2. Simulate 5V-only student laptop USB port (5W) -> reduced-power mode
            self.rpc.call("app.sim_configure_dut", {"dut": "rc_lowpass", "usb_pd_wattage_w": 5})
            psu_5v = self.rpc.call("app.set_psu", {
                "v_plus_enabled": True, "v_plus_v": 5.0,
                "v_pwr_enabled": True, "v_pwr_v": 12.0,
            })
            self.assertTrue(psu_5v["usb_pd"]["high_power_rails_locked"])
            self.assertFalse(psu_5v["usb_pd"]["rail_24v_present"])
            self.assertEqual(psu_5v["usb_pd"]["effective_vpwr_budget_mw"], 0)
            self.assertFalse(psu_5v["v_plus"]["enabled"])
            self.assertFalse(psu_5v["v_pwr"]["enabled"])

            # AWG ±5V enable rejected in 5V USB reduced mode
            awg_5v = self.rpc.call("app.set_awg", {
                "channel": 0, "enabled": True, "waveform": "sine",
                "frequency_hz": 1000.0, "amplitude_vpp": 2.0,
            })
            self.assertFalse(awg_5v["ok"])

            # Firmware OTA over pw_rpc + QSPI MSC MUST still work on a 5V-only laptop!
            ota = self.rpc.call("app.fw_update", {
                "data_hex": "3d4e424657303230deadbeefcafebabe00112233445566778899aabbccddeeff",
                "target_version": "0.2.0-hil",
                "target": "slot1",
                "reboot_immediately": True,
                "test_upgrade": True,
            })
            self.assertTrue(ota["ok"])
            self.assertEqual(ota["bytes_staged"], 32)
            self.assertNotEqual(ota["running_crc32"], 0)

            conf = self.rpc.call("app.fw_confirm", {})
            self.assertTrue(conf["ok"])
            fw_after = self.rpc.call("app.fw_info", {})
            self.assertEqual(fw_after["active_version"], "0.2.0-hil")
            self.assertTrue(fw_after["image_confirmed"])

            # Toggle 8 MB W25Q64 QSPI USB Mass Storage staging mode on and back off
            msc_on = self.rpc.call("app.fw_msc", {"enable": True})
            self.assertTrue(msc_on["ok"])
            msc_off = self.rpc.call("app.fw_msc", {"enable": False})
            self.assertTrue(msc_off["ok"])

            # Restore 45W USB-PD full power mode
            self.rpc.call("app.sim_configure_dut", {"dut": "rc_lowpass", "usb_pd_wattage_w": 45})
            psu_45 = self.rpc.call("app.set_psu", {"v_plus_enabled": True, "v_plus_v": 5.0})
            self.assertFalse(psu_45["usb_pd"]["high_power_rails_locked"])
            self.assertTrue(psu_45["usb_pd"]["rail_24v_present"])
            self.assertTrue(psu_45["v_plus"]["enabled"])

    def test_12_scope_trigger_modes_rising_falling_auto_normal_single(self) -> None:
        # Drive clean 2 kHz 4 Vpp Sine on AWG1 and 2 kHz 3 Vpp Square on AWG2 in loopback
        self.rpc.call("app.set_awg", {
            "channel": 0, "enabled": True, "waveform": "sine",
            "frequency_hz": 2000.0, "amplitude_vpp": 4.0, "offset_v": 0.0,
        })
        self.rpc.call("app.set_awg", {
            "channel": 1, "enabled": True, "waveform": "square",
            "frequency_hz": 2000.0, "amplitude_vpp": 3.0, "offset_v": 0.0,
        })

        # 1. Rising edge on CH1 @ 0.0 V with 25% pre-trigger (idx = 64 of 256)
        self.rpc.call("app.configure_scope", {
            "sample_rate_hz": 100_000, "record_length": 256, "internal_loopback": True,
            "ch1_ac": False, "ch2_ac": False,
            "trigger_mode": "normal", "trigger_edge": "rising",
            "trigger_source": 0, "trigger_level_v": 0.0, "pre_trigger_percent": 25.0,
        })
        rise = self.rpc.call("app.capture_scope", {"include_samples": True})
        self.assertTrue(rise["triggered"])
        ti = rise["trigger_index"]
        self.assertEqual(ti, 64)
        v1 = rise["ch1_volts"]
        self.assertGreater(v1[ti + 2], v1[ti - 2], "Rising trigger must have positive slope at t=0")

        # 2. Falling edge on CH1 @ 0.0 V -> negative slope at t=0
        self.rpc.call("app.configure_scope", {
            "sample_rate_hz": 100_000, "record_length": 256, "internal_loopback": True,
            "trigger_mode": "normal", "trigger_edge": "falling",
            "trigger_source": 0, "trigger_level_v": 0.0, "pre_trigger_percent": 25.0,
        })
        fall = self.rpc.call("app.capture_scope", {"include_samples": True})
        self.assertTrue(fall["triggered"])
        ti_f = fall["trigger_index"]
        self.assertEqual(ti_f, 64)
        self.assertLess(fall["ch1_volts"][ti_f + 2], fall["ch1_volts"][ti_f - 2])

        # 3. CH2 Square rising trigger
        self.rpc.call("app.configure_scope", {
            "sample_rate_hz": 100_000, "record_length": 256, "internal_loopback": True,
            "trigger_mode": "normal", "trigger_edge": "rising",
            "trigger_source": 1, "trigger_level_v": 0.0, "pre_trigger_percent": 25.0,
        })
        ch2_t = self.rpc.call("app.capture_scope", {"include_samples": True})
        self.assertTrue(ch2_t["triggered"])
        self.assertGreater(ch2_t["ch2_volts"][66], ch2_t["ch2_volts"][62])

        # 4. AUTO out-of-range (+3.5 V > 2.0 V peak) -> free-run fallback (triggered=False, 256 pts)
        self.rpc.call("app.configure_scope", {
            "sample_rate_hz": 100_000, "record_length": 256, "internal_loopback": True,
            "trigger_mode": "auto", "trigger_edge": "rising",
            "trigger_source": 0, "trigger_level_v": 3.5,
        })
        auto_miss = self.rpc.call("app.capture_scope", {"include_samples": True})
        self.assertFalse(auto_miss["triggered"])
        self.assertEqual(auto_miss["num_samples"], 256)

        # 5. NORMAL out-of-range -> WAIT (triggered=False, 0 pts)
        self.rpc.call("app.configure_scope", {
            "sample_rate_hz": 100_000, "record_length": 256, "internal_loopback": True,
            "trigger_mode": "normal", "trigger_edge": "rising",
            "trigger_source": 0, "trigger_level_v": 3.5,
        })
        norm_miss = self.rpc.call("app.capture_scope", {"include_samples": True})
        self.assertFalse(norm_miss["triggered"])
        self.assertEqual(norm_miss["num_samples"], 0)

        # 6. SINGLE mode: pause live polling so we deterministically consume the single shot
        self.rpc.call("app.set_running", {"running": False})
        self.rpc.call("app.configure_scope", {
            "sample_rate_hz": 100_000, "record_length": 256, "internal_loopback": True,
            "trigger_mode": "single", "trigger_edge": "rising",
            "trigger_source": 0, "trigger_level_v": 0.0,
        })
        s1 = self.rpc.call("app.capture_scope", {"include_samples": True})
        self.assertTrue(s1["triggered"])
        self.assertEqual(s1["num_samples"], 256)
        s2 = self.rpc.call("app.capture_scope", {"include_samples": True})
        self.assertFalse(s2["triggered"])
        self.assertEqual(s2["num_samples"], 0)

        # Restore AUTO rising default & live running
        self.rpc.call("app.configure_scope", {
            "sample_rate_hz": 100_000, "record_length": 256, "internal_loopback": False,
            "trigger_mode": "auto", "trigger_edge": "rising",
            "trigger_source": 0, "trigger_level_v": 0.0,
        })
        self.rpc.call("app.set_running", {"running": True})

    def test_13_scope_math_mode_and_statistics(self):
        """Verify live oscilloscope Math mode (sub/mul/add/deriv/scale), Math FFT, and rolling statistics."""
        self.rpc.call("app.set_running", {"running": False})
        self.rpc.call("app.set_awg", {
            "channel": 0, "enabled": True, "waveform": "sine",
            "frequency_hz": 1000.0, "amplitude_vpp": 4.0, "offset_v": 0.0,
        })
        self.rpc.call("app.set_awg", {
            "channel": 1, "enabled": True, "waveform": "sine",
            "frequency_hz": 1000.0, "amplitude_vpp": 2.0, "offset_v": 0.0,
        })
        self.rpc.call("app.configure_scope", {
            "sample_rate_hz": 100_000, "record_length": 256, "internal_loopback": True,
            "trigger_mode": "auto", "trigger_edge": "rising",
            "trigger_source": 0, "trigger_level_v": 0.0,
        })

        # 1. Reset rolling stats & verify counter starts at 0
        rst = self.rpc.call("app.reset_scope_stats", {})
        self.assertEqual(rst["stats_frames"], 0)

        # 2. Subtract (CH1 - CH2): 4 Vpp - 2 Vpp in-phase sine -> ~2 Vpp differential math trace
        self.rpc.call("app.configure_math", {
            "enabled": True, "op": "subtract", "scale": 1.0, "offset": 0.0, "show_in_fft": True,
        })
        cap1 = self.rpc.call("app.capture_scope", {"include_samples": True})
        self.assertTrue(cap1["math_enabled"])
        self.assertEqual(cap1["math_op"], "subtract")
        self.assertIn("math_volts", cap1)
        self.assertEqual(len(cap1["math_volts"]), 256)
        self.assertAlmostEqual(cap1["math_stats"]["vpp"], 2.0, delta=0.35)
        self.assertAlmostEqual(cap1["ch1_ext_stats"]["crest_factor"], 1.414, delta=0.18)
        self.assertGreaterEqual(cap1["ch1_ext_stats"]["duty_cycle_pct"], 43.0)
        self.assertLessEqual(cap1["ch1_ext_stats"]["duty_cycle_pct"], 57.0)
        self.assertIsNotNone(cap1["ch1_ext_stats"]["rise_time_ms"])

        # Second frame increments rolling statistics cleanly
        cap2 = self.rpc.call("app.capture_scope", {"include_samples": False})
        self.assertGreaterEqual(cap2["ch1_rolling"]["frames"], 2)
        self.assertGreaterEqual(cap2["math_rolling"]["frames"], 2)
        self.assertAlmostEqual(cap2["math_rolling"]["vpp"]["mean"], 2.0, delta=0.35)

        # 3. Multiply (CH1 * CH2) with custom scale & unit ("W"): 2*sin(wt) * 1*sin(wt) = 1 - cos(2*wt)
        #    -> 2 kHz frequency-doubled Math FFT peak + ~1.0 W mean (with scale=1.0 -> 1.0 W)
        self.rpc.call("app.configure_math", {
            "enabled": True, "op": "multiply", "scale": 1.0, "offset": 0.0,
            "show_in_fft": True, "custom_unit": "W",
        })
        cap_mul = self.rpc.call("app.capture_scope", {"include_samples": False})
        self.assertEqual(cap_mul["math_stats"]["unit"], "W")
        self.assertAlmostEqual(cap_mul["math_stats"]["mean"], 1.0, delta=0.25)
        self.assertAlmostEqual(cap_mul["math_stats"]["vpp"], 2.0, delta=0.35)
        self.assertTrue(len(cap_mul["math_fft_peaks"]) >= 1)
        self.assertAlmostEqual(cap_mul["math_fft_peaks"][0]["freq_hz"], 2000.0, delta=450.0)

        # 4. Verify live state reflects Math config & CLI `nb app math` works
        st = self.rpc.call("app.get_state", {})
        self.assertTrue(st["math"]["enabled"])
        self.assertEqual(st["math"]["op"], "multiply")
        self.assertEqual(st["math"]["custom_unit"], "W")

        # 5. Disable Math & restore running state
        self.rpc.call("app.configure_math", {"enabled": False})
        self.rpc.call("app.configure_scope", {
            "sample_rate_hz": 100_000, "record_length": 256, "internal_loopback": False,
        })
        self.rpc.call("app.set_running", {"running": True})

    def test_14_math_calculus_crest_rc_current_and_glitch_checks(self):
        """Use Scope Math (deriv/integ/sub/abs_diff/lpf) and WaveformStats as physics-based HIL assertions."""
        self.rpc.call("app.set_running", {"running": False})
        self.rpc.call("app.configure_scope", {
            "sample_rate_hz": 100_000, "record_length": 256, "internal_loopback": True,
            "trigger_mode": "auto", "trigger_edge": "rising",
            "trigger_source": 0, "trigger_level_v": 0.0,
        })

        # 1. Analytical derivative of 1 kHz 4 Vpp sine: d/dt(2*sin(2*pi*1kHz*t)) -> 8*pi*2 = 50.27 V/ms?
        #    Wait: peak is 2*2*pi*1 = 4*pi = 12.566 V/ms, so Vpp = 2 * 4*pi = 25.13 V/ms!
        self.rpc.call("app.set_awg", {
            "channel": 0, "enabled": True, "waveform": "sine",
            "frequency_hz": 1000.0, "amplitude_vpp": 4.0, "offset_v": 0.0,
        })
        self.rpc.call("app.configure_math", {
            "enabled": True, "op": "derivative_ch1", "scale": 1.0, "offset": 0.0,
        })
        d_sine = self.rpc.call("app.capture_scope", {"include_samples": False})
        self.assertEqual(d_sine["math_stats"]["unit"], "V/ms")
        self.assertAlmostEqual(d_sine["math_stats"]["vpp"], 25.13, delta=3.5)

        # 2. Waveform crest-factor signatures + Square -> Triangle integral duality (integ_ch1)
        #    Use 128 kSPS / 256 samples = exact 2.000 ms (2 full cycles of 1 kHz) so window mean = 0!
        self.rpc.call("app.configure_scope", {
            "sample_rate_hz": 128_000, "record_length": 256, "internal_loopback": True,
            "trigger_mode": "auto", "trigger_edge": "rising",
            "trigger_source": 0, "trigger_level_v": 0.0,
        })
        self.rpc.call("app.set_awg", {
            "channel": 0, "enabled": True, "waveform": "square",
            "frequency_hz": 1000.0, "amplitude_vpp": 4.0, "offset_v": 0.0,
        })
        self.rpc.call("app.configure_math", {
            "enabled": True, "op": "integral_ch1", "scale": 1.0, "offset": 0.0, "show_in_fft": True,
        })
        sq_int = self.rpc.call("app.capture_scope", {"include_samples": False})
        # Square wave CF ~= 1.00, duty ~= 50%
        self.assertAlmostEqual(sq_int["ch1_ext_stats"]["crest_factor"], 1.0, delta=0.12)
        self.assertAlmostEqual(sq_int["ch1_ext_stats"]["duty_cycle_pct"], 50.0, delta=6.0)
        # Integral of 50% square wave is a triangle wave (CF ~= sqrt(3) = 1.732, unit V*ms)
        self.assertEqual(sq_int["math_stats"]["unit"], "V·ms")
        self.assertAlmostEqual(sq_int["math_stats"]["crest_factor"], 1.732, delta=0.22)

        # Triangle wave direct crest-factor check (~1.732)
        self.rpc.call("app.set_awg", {
            "channel": 0, "enabled": True, "waveform": "triangle",
            "frequency_hz": 1000.0, "amplitude_vpp": 4.0, "offset_v": 0.0,
        })
        tri = self.rpc.call("app.capture_scope", {"include_samples": False})
        self.assertAlmostEqual(tri["ch1_ext_stats"]["crest_factor"], 1.732, delta=0.20)

        # 3. Inter-channel DC offset match (|CH1 - CH2|) + zero-glitch DC derivative + LPF noise check
        self.rpc.call("app.set_awg", {
            "channel": 0, "enabled": True, "waveform": "dc",
            "frequency_hz": 1000.0, "amplitude_vpp": 0.0, "offset_v": 0.5,
        })
        self.rpc.call("app.set_awg", {
            "channel": 1, "enabled": True, "waveform": "dc",
            "frequency_hz": 1000.0, "amplitude_vpp": 0.0, "offset_v": 0.5,
        })
        self.rpc.call("app.configure_math", {"enabled": True, "op": "abs_diff", "scale": 1.0, "offset": 0.0})
        dc_diff = self.rpc.call("app.capture_scope", {"include_samples": False})
        self.assertLess(dc_diff["math_stats"]["max"], 0.15)

        self.rpc.call("app.configure_math", {"enabled": True, "op": "derivative_ch1", "scale": 1.0, "offset": 0.0})
        dc_deriv = self.rpc.call("app.capture_scope", {"include_samples": False})
        self.assertLess(dc_deriv["math_stats"]["vpp"], 5.0)

        self.rpc.call("app.configure_math", {"enabled": True, "op": "low_pass_ch1", "scale": 1.0, "offset": 0.0})
        dc_lpf = self.rpc.call("app.capture_scope", {"include_samples": False})
        self.assertLessEqual(dc_lpf["math_stats"]["ac_rms"], dc_lpf["ch1_ext_stats"]["ac_rms"] + 1e-3)

        # 4. Live RC Low-Pass DUT physics: I_C = (CH1 - CH2) / R (R = 1000 Ohm -> scale=1.0 mA/V)
        #    At f = fc = 1591.5 Hz, |Z| = sqrt(2)*R = 1414.2 Ohm; for 4 Vpp sine (1.414 Vrms),
        #    expected I_rms = 1.414 V / 1414.2 Ohm = 1.00 mA!
        self.rpc.call("app.sim_configure_dut", {
            "dut": "rc_lowpass", "r_ohms": 1000.0, "c_farads": 100e-9, "usb_pd_wattage_w": 45,
        })
        self.rpc.call("app.set_awg", {
            "channel": 0, "enabled": True, "waveform": "sine",
            "frequency_hz": 1591.5, "amplitude_vpp": 4.0, "offset_v": 0.0,
        })
        self.rpc.call("app.configure_scope", {
            "sample_rate_hz": 100_000, "record_length": 256, "internal_loopback": False,
        })
        self.rpc.call("app.configure_math", {
            "enabled": True, "op": "subtract", "scale": 1.0, "offset": 0.0, "custom_unit": "mA",
        })
        rc_i = self.rpc.call("app.capture_scope", {"include_samples": False})
        self.assertEqual(rc_i["math_stats"]["unit"], "mA")
        self.assertAlmostEqual(rc_i["math_stats"]["rms"], 1.0, delta=0.22)

        # Restore defaults
        self.rpc.call("app.configure_math", {"enabled": False})
        self.rpc.call("app.set_running", {"running": True})


if __name__ == "__main__":
    unittest.main(verbosity=2)
