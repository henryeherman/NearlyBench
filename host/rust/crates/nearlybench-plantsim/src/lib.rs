// Copyright 2026 NearlyBench Contributors
// SPDX-License-Identifier: Apache-2.0

pub mod devices;
pub mod plant;
pub mod protocol;

pub use devices::{VirtualHusb238, VirtualIna219, VirtualMcp4251};
pub use plant::{serve_qemu_virtbus, PlantFaults, PlantSnapshot, VirtualHardwarePlant};
pub use protocol::{BusFrame, FrameDecoder};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::{
        decode_single, encode_frame, OP_ADC_READ, OP_DAC_WRITE, OP_I2C_WRITE_READ,
        OP_SPI_TRANSCEIVE, STATUS_EIO, STATUS_OK,
    };

    #[test]
    fn closed_loop_mcp4251_spi_drives_ina219_i2c_voltage_and_current() {
        let mut plant = VirtualHardwarePlant::default();
        // 1. Write MCP4251 wiper 0 = 128 -> 5.00V across 50 Ohm load = 100 mA
        let spi_req = BusFrame {
            op: OP_SPI_TRANSCEIVE,
            seq: 1,
            payload: vec![0, 2, 0x00, 0x80],
        };
        let spi_resp = decode_single(&plant.handle_frame(&spi_req)).unwrap();
        assert_eq!(spi_resp.payload[0], STATUS_OK);
        assert_eq!(plant.mcp4251.wiper0, 128);

        // 2. Read INA219 @ 0x40 bus voltage register (0x02) -> 5.000V
        let bus_req = BusFrame {
            op: OP_I2C_WRITE_READ,
            seq: 2,
            payload: vec![0x40, 1, 2, 0x02],
        };
        let bus_resp = decode_single(&plant.handle_frame(&bus_req)).unwrap();
        assert_eq!(bus_resp.payload[0], STATUS_OK);
        let bus_raw = u16::from_be_bytes([bus_resp.payload[2], bus_resp.payload[3]]);
        let bus_v = ((bus_raw >> 3) as f32) * 0.004;
        assert!((bus_v - 5.0).abs() < 0.02, "expected ~5.0V, got {bus_v}");

        // 3. Read INA219 @ 0x40 shunt register (0x01) -> 100 mA * 0.1 Ohm = 10 mV = 1000 counts
        let shunt_req = BusFrame {
            op: OP_I2C_WRITE_READ,
            seq: 3,
            payload: vec![0x40, 1, 2, 0x01],
        };
        let shunt_resp = decode_single(&plant.handle_frame(&shunt_req)).unwrap();
        let shunt_raw = i16::from_be_bytes([shunt_resp.payload[2], shunt_resp.payload[3]]);
        let current_ma = ((shunt_raw as f32) * 10e-6 / 0.100) * 1000.0;
        assert!((current_ma - 100.0).abs() < 1.0, "got {current_ma} mA");
    }

    #[test]
    fn usb_5v_mode_locks_out_24v_brick_and_nack_fault_injection_works() {
        let mut plant = VirtualHardwarePlant::default();
        plant.set_charger_wattage(5);
        assert_eq!(plant.husb238.negotiated_mv(), 5000);

        // Even with wiper set to 128, V+ stays 0V when 24V_ISO brick is in UVLO
        let _ = plant.handle_frame(&BusFrame {
            op: OP_SPI_TRANSCEIVE,
            seq: 1,
            payload: vec![0, 2, 0x00, 0x80],
        });
        assert_eq!(plant.ina_vplus.bus_voltage_v, 0.0);

        // Inject HUSB238 I2C NACK fault -> bus returns EIO (5)
        plant.set_faults(PlantFaults {
            husb238_nack: true,
            ..Default::default()
        });
        let nack_resp = decode_single(&plant.handle_frame(&BusFrame {
            op: OP_I2C_WRITE_READ,
            seq: 2,
            payload: vec![0x08, 1, 2, 0x00],
        }))
        .unwrap();
        assert_eq!(nack_resp.payload[0], STATUS_EIO);
    }

    #[test]
    fn adc_and_dac_bridge_round_trip() {
        let mut plant = VirtualHardwarePlant {
            dmm_external_v: 1.65,
            ..Default::default()
        };
        let adc_resp = decode_single(&plant.handle_frame(&BusFrame {
            op: OP_ADC_READ,
            seq: 4,
            payload: vec![0],
        }))
        .unwrap();
        assert_eq!(adc_resp.payload[0], STATUS_OK);
        let raw = u16::from_le_bytes([adc_resp.payload[1], adc_resp.payload[2]]);
        assert!((raw as i32 - 2048).abs() <= 2);

        let dac_resp = decode_single(&plant.handle_frame(&BusFrame {
            op: OP_DAC_WRITE,
            seq: 5,
            payload: vec![1, 0xFF, 0x0F],
        }))
        .unwrap();
        assert_eq!(dac_resp.payload[0], STATUS_OK);
        assert_eq!(plant.dac_codes[1], 4095);

        // Verify streaming resync over noisy preamble bytes
        let mut wire = vec![0xAA, 0xBB, 0x4E, 0x00];
        wire.extend_from_slice(&encode_frame(OP_ADC_READ, 9, &[0]));
        let mut dec = FrameDecoder::default();
        let frames = dec.push(&wire);
        assert_eq!(frames.len(), 1);
        assert_eq!(frames[0].as_ref().unwrap().seq, 9);
    }
}
