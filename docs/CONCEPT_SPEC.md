# **NearlyBench: Hardware & Architecture Specification**

> **PLAN OF RECORD (POR) UPDATE — December 31, 2026:**
> The **Plan of Record (POR) MCU** is now the **WCH CH32H417QEU6** (QFN-128, dual RISC-V QingKe V5F @ 480 MHz + V3F @ 120 MHz, live on MuseLab `nanoCH32H417`) because it delivers a **simpler, dramatically cheaper at-cost BOM (~\$30.30 est. in [`hardware/bom/bom_qty25.csv`](../hardware/bom/bom_qty25.csv) @ Qty 25; target \$25–\$32, incl. `+$0.40` Rev1 BIST/Cal/Thermal hardware, excluding user-supplied Class II 30W–65W USB-C PD wall brick)** while integrating **5 Gbps USB 3.0 SuperSpeed (`USBSS`)**, **1.5 kVrms isolated 10/100M Ethernet** (`HR911105A` MagJack, zero-config IPv6 Link-Local `fe80::` + IPv4 + mDNS), **on-chip USB-C PD (`PB3/PB4`)**, **dual 12-bit DMA DACs**, **dual simultaneous 12-bit ADCs**, and a **20 MSPS 10-bit HSADC** (dropping the ~\$25+ of external `ADuM3165`, `ISO1640`, `HUSB238`, `B0505S`, `TXS0108E`, external `AD9288`, and 30W isolated DC-DC brick — archived in [`hardware/bom/bom_mcxn947_legacy.csv`](../hardware/bom/bom_mcxn947_legacy.csv)). **Rev1 locks Scope acquisition to the internal 20 MSPS HSADC + dual ADC1/ADC2** (external dual `AD9288`/UHSIF `>10 MSPS/ch` simultaneous ADC is deferred to Rev2/Pro via a 50-mil DNP `J_EXT_ADC` header). Floating 1.5 kV measurements remain supported via the built-in isolated Ethernet port (`J11`) + a user-supplied Class II 30W–65W USB-C PD wall brick on `J3`. Pre-layout KiCad rules, pinout audit, and the 17-item BIST/Self-Cal matrix are tracked in [`docs/SCHEMATIC_CHECKLIST_CH32H417.md`](SCHEMATIC_CHECKLIST_CH32H417.md), [`docs/PINOUT_CH32H417.md`](PINOUT_CH32H417.md), and [`docs/SELF_TEST_AND_CALIBRATION.md`](SELF_TEST_AND_CALIBRATION.md). Additionally, the `SN74LVC4T245` DIO0–7 level-shifter stage adds `OE#` tri-state (MCU internal pull-up/pull-down + walking-1 A-side BIST) plus weak `100 kΩ` B-side pull-downs and a P-FET-gated `4.7 kΩ` `VREF_OUT` pull-up bank (enabling both Bus Pirate `P` I2C/1-Wire pull-ups and 100% zero-wire end-to-end BIST!).
>
> See **[`docs/HARDWARE_DIAGRAMS.md`](HARDWARE_DIAGRAMS.md)** for the KiCad-ready **CH32H417 POR Power-Only Diagram** and **Communication Bus Diagram (grouped by power domain)**. The **NXP MCX N947** 1.5 kV USB-isolated specification preserved below (and in [`docs/PINOUT_MCXN947.md`](PINOUT_MCXN947.md)) is retained as the **Alternative Design**.

System Engineering & Interface Specification — Target Qty 25 PCBA Revision

## **1\. Overview & Project Goals**

* **Purpose:** NearlyBench is a low-cost, open-source, student-proof USB test and measurement instrument designed for introductory through advanced undergraduate circuits courses. Supports progressive curricula from basic DC/Ohm's law, to IR LED Morse code, audio/optical modulation, and intermediate RF/FM heterodyne demonstrations.  
* **Target Unit Cost:** \~\$36.50 to \$38.50 per unit at quantity 25 via JLCPCB PCBA (surface-mount assembly with standard passives, 30W isolated DC-DC brick, ISO1640, and 3A programmable buck stage).  
* **Core Microcontroller:** NXP MCX N947VNL (HLQFP-100 package for custom PCB; FRDM-MCXN947 dev kit uses VFBGA-184 MCXN947VDF; dual ARM Cortex-M33 cores @ 150 MHz, 2 MB on-chip Flash, integrated 480 Mbps High-Speed USB PHY, 3× DACs, 3× internal operational amplifiers, and SmartDMA / FlexIO high-speed parallel peripherals).  
* **High-Speed Data & Power Delivery:** Single USB-C interface providing up to 45W–65W USB-C PD sink capability (15V–20V negotiated dynamically via I2C-controlled HUSB238 bridged across the isolation barrier via an ISO1640 I2C isolator, based on Adafruit PID 5807/5991) and 480 Mbps High-Speed USB 2.0 communication. Galvanically isolated to 1.5 kV continuous across an isolation moat via an Analog Devices ADuM3165 digital isolator and a 30W isolated DC-DC brick converter (+24V\_ISO output).  
* **Prototyping & Bring-Up Platform:** NXP FRDM-MCXN947 evaluation board (target delivery February 2027\) utilized for initial firmware driver verification, SmartDMA ADC ingestion, and USB stack deployment prior to final custom board spin.  
* **Firmware & Software Stack:** Zephyr RTOS paired with Google Pigweed micro-framework (`pw_rpc`, `pw_web`, `pw_transfer`, `pw_system`, `pw_console`). Enables a zero-installation, browser-based WebUSB/WebGL client compatible with standard operating systems and student Chromebooks.  
* More full featured rust software app with API targeted for AI agent use.

## **2\. Front-Panel & Physical Connector Layout (~140–160 mm × 90–100 mm 4-Layer PCB in Extruded Aluminum Enclosure)**

The instrument is engineered onto a ~140–160 mm × 90–100 mm four-layer stackup that slides into a standard extruded aluminum enclosure (160 × 100 × 35–40 mm or 140 × 100 × 35 mm) with custom silkscreened FR4 front and rear end-plates. This housing provides passive heatsinking for `V_PWR` and the bipolar linear stage, EMI shielding, and a straight-line 1.5 kV isolation moat, while partitioning all analog jacks onto the front panel and all digital/host connections onto the rear panel for clean bench ergonomics.

| PCB Edge | Connector Type | Signal Designation | Functional Characteristics & Protection |
| :---- | :---- | :---- | :---- |
| **Front Edge (Analog)** | 4× Right-Angle PCB BNC Jacks (~15–19 mm pitch) | **CH1** (Scope Ch 1) | 1 MΩ \|\| 15 pF input impedance, ±15V continuous tolerance, standard 1x/10x passive probe support. |
|  |  | **CH2** (Scope Ch 2) | 1 MΩ \|\| 15 pF input impedance, ±15V continuous tolerance, AC/DC coupled. |
|  |  | **AWG 1** (Gen 1) | 50 Ω output impedance, ±5V swing into Hi-Z (±2.5V into 50 Ω), short-circuit safe. |
|  |  | **AWG 2** (Gen 2) | 50 Ω output impedance, ±5V swing into Hi-Z (±2.5V into 50 Ω), independent DAC source. |
|  | 5× 4 mm Shrouded Banana Jacks (~15–19 mm pitch) | **Red (V+)** | Precision bipolar positive DC supply: 0V to +10V @ 300 mA, low-noise linear op-amp output with closed-loop telemetry and foldback. |
|  |  | **Blue (V-)** | Precision bipolar negative DC supply: 0V to -10V @ 300 mA, low-noise linear op-amp output with closed-loop telemetry and foldback. |
|  |  | **Orange (V\_PWR)** | High-power single-ended DC supply: 0.8V to 18V @ up to 2.5A (~24W–25W continuous, dynamically capped to `min(PD_contract, 26W - rail_overhead)` by the 30W isolated DC-DC brick), programmable buck + electronic fuse. |
|  |  | **Black (GND)** | Common isolated reference node (`GND_ISO`). |
|  |  | **Yellow (DMM)** | Multiplexed DMM input for Voltage, Resistance, and Diode drops. ±30V tolerant. |
| **Rear Edge (Digital & Host)** | 1× USB-C Receptacle | **USB-C PD / Data** | Host domain (`GND_HOST`): 45W–65W USB-C PD sink (15V–20V via HUSB238) + 480 Mbps High-Speed USB 2.0 isolated across the 1.5 kV moat. |
|  | 1× 2×6 0.1" Shrouded Header | **Top Row** | DIO 0 (`SWCLK`), DIO 1 (`SWDIO`), DIO 2 (`nRESET`), DIO 3 (Target RX), DIO 4 (Target TX), DIO 5 (Logic Analyzer / Bus Pirate / CMSIS-DAP v2). |
|  |  | **Bottom Row** | DIO 6, DIO 7, `VREF_OUT` (1.8V / 3.3V / 5.0V selectable), 3× `GND_ISO` pins. |

*Grounding & Enclosure Isolation Architecture:* All BNC outer shells, the digital ground pins, and the Black banana jack connect directly to the internal isolated ground plane (`GND_ISO`). `GND_ISO` floats safely with respect to the computer host chassis ground and mains Earth ground across the 1.5 kV galvanic isolation barrier. The **USB-C shell (`GND_HOST`) must never be tied to the aluminum enclosure**; either use insulated-body BNC jacks or tie the aluminum case solely to `GND_ISO` via one mounting hole while maintaining an oversized air gap and non-conductive FR4 rear end-plate around the USB-C cutout so the 1.5 kV isolation barrier is never shorted across the chassis. A dedicated inline DMM current jack is deliberately omitted; current monitoring is achieved non-invasively via internal high-side INA219/INA226 monitors on V+, V-, and V\_PWR, alongside an automated software-driven impedance/current calculation engine.

## **3\. Student-Proof Protection Scheme (AD3 Comparison)**

The Digilent Analog Discovery 3 (AD3) achieves high educational reliability by omitting unfused current shunt inputs—the leading cause of blown components and blown fuses in undergraduate teaching laboratories. This design adopts and extends that methodology, achieving complete recovery across all interfaces without user-replaceable fuses.

| Subsystem / Interface | Analog Discovery 3 Architecture | Our Classroom Lab Implementation | Fault Tolerance & Recovery Mechanism |
| :---- | :---- | :---- | :---- |
| **Oscilloscope (CH1, CH2)** | High-impedance compensated divider followed by internal clamping diodes to internal rails. | Compensated 1 MΩ divider (900 kΩ / 100 kΩ matched with 15 pF / 135 pF capacitive trimmer network), 1 kΩ series carbon-film surge resistor, and BAT54S low-leakage Schottky clamps to 3.3V and `GND_ISO` ahead of an OPA2350 rail-to-rail buffer. | Sustains continuous ±15V connection on 1x mode (±30V transient/spike tolerant). Clamps clamp fault energy into supply decoupling without latchup. |
| **Function Generator (AWG 1, AWG 2\)** | Operational amplifier driver with passive series termination resistor. | High-speed, high-output current LMH6643 buffer preceded by reconstruction low-pass filter, routed through a discrete 50 Ω 0.5W precision series resistor. | Indefinite short-circuit to `GND_ISO` or accidental connection to live signals up to ±12V without thermal damage due to buffer internal thermal limits. |
| **Bipolar Power Rails (V+, V-)** | Integrated PMIC with software-monitored current limits and thermal shutdown. | OPA2544 high-voltage power op-amps driven by dual filtered PWM/DAC setpoints, monitored by high-side INA219 current/voltage monitors on the output rails. | Hardware and firmware electronic circuit breaker: hardware current-foldback trips at 300 mA default. Self-resetting via WebUI soft toggle once the short is removed. |
| **High-Power Single-Ended Rail (V\_PWR)** | Not present (only low-current ±5V rails). | Synchronous 3A buck regulator (TPS54302 / MP2315) fed from \+24V\_ISO, steered via digital potentiometer/DAC, monitored by a dedicated high-side INA226/INA219 sensor with P-FET load switch and reverse-current blocking diode. | Dynamic firmware power-budgeting (caps V\_PWR current limit based on negotiated USB-C PD PDO from HUSB238, up to 2.5A) plus fast hardware/firmware over-current foldback and thermal shutdown. |
| **DMM V/Ω Banana Jack** | Dedicated DMM omitted; scope inputs reused for basic voltage readings. | Dedicated front-panel jack multiplexed between an auto-ranging current-source excitation branch (for Ω/diode) and a 100 kΩ clamped attenuation divider. Excitation branch incorporates a 220 Ω PTC resettable polyfuse and a series BAT54 blocking diode. | Survives direct continuous connection to ±30V DC while in resistance measurement mode. Polyfuse high-impedance state trips within 15 ms, self-recovering once disconnected. |
| **Digital I/O (DIO 0–7)** | Direct FPGA I/O routed through low-voltage series PTCs and bidirectional ESD arrays. | TXS0108E bidirectional voltage-level translator protected on every channel by a 220 Ω 0603 PTC polyfuse and BAT54S rail clamping array. | Pin lines survive continuous dead-short to ±10V power rails or wrong-voltage logic injections (1.8V, 3.3V, 5V compatible). |

## **4\. Isolated 15V USB-C PD & 480 Mbps High-Speed USB Architecture**

The system utilizes an isolated split architecture. Power delivery and USB communications are isolated across a strict 2.5 mm to 3.0 mm copper-free routing gap traversing all four PCB layers.

```
[Host PC USB-C]
       |
       +---> [USB D+/D-] ----> [USBLC6-2SC6] ----> [ADuM3165 (Side 1)]
       |                                                  |
       |                                          === 1.5 kV MOAT ===
       |                                                  |
       |                                           [ADuM3165 (Side 2)] ---> [MCX N947 USB1 HS PHY]
       |
       +---> [I2C SDA/SCL] --> [HUSB238 (0x08)] -> [ISO1640 Isolator] ----> [MCX N947 LPI2C1]
       |
       +---> [VBUS (15V-20V)] -------------------> [AO3401A P-FET] -------> [30W Isolated DC-DC]
                                                                                    |
                                                                            === 1.5 kV MOAT ===
                                                                                    |
                                                                            [+24V_ISO Rail]
                                                                                    |
       +------------------------------------+---------------------------------------+-----------------------------+
       |                                    |                                                                     |
[Buck to +12V_ISO]                   [V_PWR 3A Buck]                                               [TPS54302 Buck]
       |                                    | (0.8V to 18V @ 2.5A)                                                |
       +---> [OPA2544 ±10V Stage]           +---> [Orange Banana Jack]                                     [+3.3V_ISO Logic]
       |                                          (INA226 Telemetry)
[TPS5430 Inverter]
       |
 [-12V_ISO Rail]
```

### **Upstream (Host Domain)**

* **USB-C Interface:** Receptacle with CC1/CC2 lines terminated to a Hiseeu HUSB238 PD sink controller configured for I2C control (address 0x08). The I2C bus is bridged across the 1.5 kV isolation barrier via an ISO1640 bidirectional I2C isolator, enabling the MCX N947 to query charger PDO capabilities and dynamically request 15V or 20V up to 45W–65W (based on Adafruit PID 5807/5991).  
* **Transient & Inrush Protection:** The VBUS input passes through a bidirectional SMBJ24CA TVS diode, feeding an AO3401A P-channel MOSFET soft-start load switch to constrain hot-plug inrush current to \< 500 mA.  
* **Galvanic Power Conversion (Dual-Path: Universal 5V USB + Full 30W USB-PD):**
  * **Always-On Aux Isolated Logic Path (Works on ALL 5V-only laptops/Chromebooks):** Host `VBUS` (4.5V–20V) feeds a tiny wide-input `4.5V–28V → 5.0V` buck (`MP2315GJ`) driving a 2W 1.5 kV isolated `5V → +5V_ISO` converter (`B0505S-2WR3`), OR-combined into the isolated logic rail. Even on a standard 5V-only USB port, the MCU, USB-HS, Scope (`CH1`/`CH2`), DMM, Logic Analyzer (`DIO 0–7`), Bus Pirate, CMSIS-DAP v2, QSPI/MSC staging, and ROM ISP/OTA flashing all work seamlessly in **`POWER_MODE_USB_5V_REDUCED`** (while `V_PWR`, `V+`/`V-`, and ±5V AWG remain cleanly locked out until USB-PD ≥ 12V is negotiated).
  * **Full-Power Isolated Path (USB-PD ≥ 12V–20V):** Host `VBUS` feeds a **Mornsun `URB2424YMD-30WR3`** (`1" × 1"`, `25.4 × 25.4 × 11.7 mm`, 6-sided metal EMI shield, `9V–36V` input → `+24V_ISO @ 1.25A`, 89–90% eff, 1.5 kV DC isolation; pin-compatible with 15W `URB2424YMD-15WR3`, 20W `URB2424YMD-20WR3`, and Mean Well `SKMW30F-24`). Includes an input LC EMI filter (`10 µH` + `100 µF`), Class Y1/Y2 `1–2.2 nF` safety cap across the moat, and a 1–2 mm silicone thermal pad coupling its ~3.7W full-load heat to the aluminum enclosure ceiling. `PIO1_6` (`PG_24V_ISO`) notifies firmware when `+24V_ISO` is live, unlocking `V+`/`V-` (±10V), full `±5V` AWG, and `V_PWR` (dynamically capped to `min(PD_contract, 26W - rail_overhead)`).  
* **Upstream High-Speed Data:** USB 2.0 D+/D- lines pass through a low-capacitance USBLC6-2SC6 ESD protection diode array and terminate directly at Side 1 of an Analog Devices ADuM3165 high-speed digital isolator. Side 1 is powered exclusively from a 3.3V low-dropout regulator derived from host VBUS.

### **Isolation Moat**

* A continuous 2.5 mm to 3.0 mm keepout zone extends across all four internal and external copper layers, separating the primary ground (`GND_HOST`) from the secondary instrumentation ground (`GND_ISO`). No copper traces, plane fills, or component pads bridge this boundary except the opto/capacitive isolator packages and safety-rated class Y1/Y2 decoupling capacitors.

### **Downstream (Isolated Instrumentation Domain)**

* **High-Speed Data & Control Reception:** Side 2 of the ADuM3165 connects via 90 Ω controlled differential impedance traces to the on-chip High-Speed USB PHY (`USB1_DP`, `USB1_DM`) of the MCX N947. Secondary side of the ISO1640 connects to MCX N947 LPI2C1 lines for runtime PD telemetry and voltage contract negotiation.  
* **Secondary Power Rails:** The \+24V\_ISO primary isolated rail distributes to:  
  * A synchronous step-down stage generating \+12V\_ISO to supply the precision OPA2544 bipolar power op-amps and a TPS5430 switching inverter providing \-12V\_ISO for analog rails.  
  * A dedicated programmable 3A synchronous buck stage producing high-power single-ended V\_PWR (0.8V to 18V @ 2.5A) with electronic load-switch disconnect and INA226/INA219 telemetry.  
  * Linear low-noise LDOs generating clean analog rails (+3.0V `VDDA_ADC`, \+5.0V `VCC_OPAMP`).  
* **High-Speed Layout Routing:** USB differential pairs maintain 90 Ω ± 10% impedance with length matching within 0.15 mm and stubs restricted to \< 2.0 mm. Analog ground (`AGND`) and `GND_ISO` are bridged at a single star point directly under the dual-channel ADC.

## **5\. MCX N947VDF (HLQFP-100) Functional Allocation & Pinout Table**

The table below defines the peripheral assignment for the NXP MCX N947 in the HLQFP-100 package. Target bring-up verifies these logical assignments against the FRDM-MCXN947 development platform before final gerber generation.

| Subsystem / Function | Assigned Peripheral | Pin Count | Representative Signal Names / Pin Allocations | Hardware Implementation Details |
| :---- | :---- | :---- | :---- | :---- |
| **High-Speed USB** | Integrated USB1 HS PHY | 2 | `USB1_DP` (Pin 40), `USB1_DM` (Pin 41\) | Wired to ADuM3165 Side 2; on-chip termination enabled; 480 Mbps operation. |
| **Dual Scope ADC** | SmartDMA / FlexIO0 Parallel Bus | 17 | `FLEXIO0_D0`–`D15` (Port P2\_0 to P2\_15), `CTIMER0_MAT0` (P1\_4) | 16-bit wide bus capturing interleaved CH1/CH2 bytes from external AD9288BSTZ-40 @ 40 MSPS. Clock driven via FlexPWM/CTimer. |
| **AWG Outputs** | DAC0, DAC1 via SmartDMA | 2 | `DAC0_OUT` (P0\_16), `DAC1_OUT` (P0\_17) | Internal 12-bit DACs routed to dual LMH6643 line drivers via circular DMA ring buffers. |
| **Logic Analyzer / Bus Pirate** | FlexIO1 / GPIO Ports | 8 | `P3_0` to `P3_7` (Configurable as GPIO, FlexIO, LPUART, LPSPI, LPI2C) | Buffered through TXS0108E bidirectional transceiver with PTC/diode clamps. Supports PulseView/SUMP and interactive CLI. |
| **AFE Gain & Coupling** | GPIO / Standard Drive | 6 | `P1_8` (AC/DC CH1), `P1_9` (Attn CH1), `P1_10` (AC/DC CH2), `P1_11` (Attn CH2), `P1_12`..`13` (Mux Addr) | Controls low-resistance 74HC4051 analog multiplexers selecting attenuation factor and coupling capacitors. |
| **Telemetry & Rail Control** | LPI2C1 & LPSPI1 | 6 | `LPI2C1_SCL` (P0\_24), `LPI2C1_SDA` (P0\_25), `LPSPI1_SCK` (P1\_20), `MOSI` (P1\_21), `MISO` (P1\_22), `CS` (P1\_23) | LPI2C1 communicates with the HUSB238 PD controller (via ISO1640 isolator) and monitors 3× INA219/INA226 sensors (V+, V-, V\_PWR). LPSPI1 (or DAC2\_OUT / FlexPWM) drives an MCP4251 digital potentiometer adjusting DC power stage references, including the V\_PWR buck output voltage. |
| **DMM ADC Sense** | 16-bit SAR ADC0 Channel | 2 | `ADC0_CH0` (P0\_10), `ADC0_CH1` (P0\_11) | High-precision conversion node reading the scaled, clamped DMM voltage/resistance divider network. |
| **System Clocks & JTAG** | XTAL, SWD Interface | 4 | `XTAL_IN` (Pin 12), `XTAL_OUT` (Pin 13), `SWD_DIO` (Pin 95), `SWD_CLK` (Pin 94\) | 24 MHz fundamental crystal for PLL stabilization and system SWD bring-up header. |

*Note: Final physical pin numbering corresponds to the preliminary NXP HLQFP-100 pinout map and must be re-verified using MCUXpresso Config Tools against device errata prior to board sign-off.*

## **6\. Software Stack (Zephyr RTOS \+ Pigweed)**

The software architecture leverages an RTOS base coupled to an extensible embedded communication framework to provide browser-first execution without native driver installations.

```
       +-------------------------------------------------------------+
       |               Web Browser (Chrome / Edge)                   |
       |  TypeScript UI  |  WebGL Oscilloscope  |  pw_web Client     |
       +-------------------------------------------------------------+
                                      | WebUSB (High-Speed 480 Mbps)
       +-------------------------------------------------------------+
       |                  Zephyr RTOS USB Subsystem                  |
       |             [udc-mcux-ehci] Endpoint Controller             |
       +-------------------------------------------------------------+
               |                       |                      |
      (EP1: WebUSB Bulk)      (EP2: CDC-ACM #1)      (EP3: CDC-ACM #2)
               |                       |                      |
       +---------------+       +---------------+      +---------------+
       | Pigweed RPC   |       | SUMP Engine   |      | Bus Pirate    |
       | pw_transfer   |       | (PulseView /  |      | Interactive   |
       | lab_instr.*   |       |  sigrok)      |      | CLI Engine    |
       +---------------+       +---------------+      +---------------+
```

### **Core Pigweed Modules**

* **pw\_rpc:** Provides structured, typed RPC invocation over high-speed WebUSB endpoints to orchestrate triggers, timebases, voltage offsets, and operation modes.  
* **pw\_web:** Powers the zero-install web application hosted via GitHub Pages, communicating directly via the WebUSB API to render multi-channel real-time canvas traces via WebGL.  
* **pw\_transfer:** Delivers structured streaming for large raw capture buffers, supporting deep logic analyzer and oscilloscope memory acquisitions.  
* **pw\_system & pw\_console:** Implements tokenized logging and an interactive developer/student shell on a dedicated virtual COM port.

### **Interface Protocol Definitions (`lab_instrument.proto`)**

The system schema implements the following RPC services:

* `ScopeService`: `Configure(Timebase, TriggerSettings)` and `StreamSamples(ChannelMask) returns (stream ScopeFrame)`.  
* `AwgService`: `SetChannel(ChannelId, WaveformParams)` and `UploadArbitrary(ChannelId, stream BufferChunk)`.  
* `PowerSupplyService`: `SetRails(VPlusTarget, VMinusTarget, VPwrTarget, CurrentLimits, VPwrCurrentLimit)` and `GetTelemetry() returns (stream PowerReadings)` (including negotiated USB-C PD wattage, rail voltages, and shunt currents).  
* `DmmService`: `ConfigureMode(Volts, Ohms, Diode)` and `Measure() returns (DmmReading)`.  
* `CalibrationService`: `RunSelfTest()`, `RunSelfCalibration()`, `GetCalibration()`.
* `DapService`: `Configure()`, `ProbeTarget()`, `ResetTarget()`, `FlashChunk()`, `GetStatus()`.
* `FirmwareService`: `GetFirmwareInfo()`, `BeginUpdate()`, `WriteChunk()`, `FinalizeAndReboot()`, `ConfirmImage()`, `EnterMassStorageMode()` — streams signed MCUboot images over the existing WebUSB `IF0` `pw_rpc` pipe (0 extra USB endpoints) into Bank 1 `slot1_partition` (or 8 MB `W25Q64` QSPI staging) and can switch the instrument into standalone **USB Mass Storage (MSC)** drag-and-drop staging mode.

### **USB Composite Endpoint Architecture**

1. **WebUSB Bulk Interface (Interface 0, Endpoints 0x01 OUT / 0x81 IN):** Primary pipe serving `pw_rpc` payloads, high-speed oscilloscope frames, and bidirectional control streams.  
2. **USB CDC-ACM Class #1 (Interface 1 & 2):** Virtual serial device implementing the SUMP logic analyzer protocol for plug-and-play operation with desktop PulseView and sigrok.  
3. **USB CDC-ACM #2 (Interface 3 & 4):** Standard VT100 interactive command-line interface for the integrated Bus Pirate peripheral emulator (UART, SPI, I2C, 1-Wire probing) — or Target UART bridge when CMSIS-DAP mode is active.
4. **CMSIS-DAP v2 Bulk Interface (Interface 5, Endpoints 0x06 OUT / 0x86 IN, MSOSv2 WinUSB):** Native ARM CMSIS-DAP v2 debug probe over `DIO0–2` (`SWCLK`, `SWDIO`, `nRESET`) using Zephyr `subsys/dap` + `zephyr,swdp-gpio` (direction-controlled `SN74LVC4T245` on `DIO0–3`) for plug-and-play flashing/debugging with OpenOCD, `probe-rs`, `pyocd`, VS Code, and `west flash` across 1.5 kV galvanic isolation.

## **7\. Estimated At-Cost BOM Summary (Qty 25, JLCPCB PCBA)**

The bill of materials is structured to leverage components commonly stocked in the JLCPCB SMT library, avoiding split sourcing and maximizing automated placement efficiency.

| Subsystem Component Group | Primary Integrated Circuits & Passives | Est. Unit Cost (USD) |
| :---- | :---- | :---- |
| **Isolated Power & USB Data** | HUSB238 PD sink, ISO1640 I2C isolator, ADuM3165 480 Mbps isolator + 24 MHz clock, **Mornsun `URB2424YMD-30WR3`** 1"×1" 30W brick (~\$11.50 LCSC; pin-compat 15W opt ~\$6.50) + input LC/Y-cap, `MP2315GJ + B0505S-2WR3` 2W 5V-USB aux iso supply, USBLC6-2SC6, SMBJ24CA | \$21.50 |
| **Microcontroller, QSPI & ADC** | NXP MCX N947VNL (HLQFP-100), **8 MB `W25Q64JVSSIQ` QSPI**, AD9288BSTZ-40, 24 MHz MCU crystal, passives | \$8.75 |
| **Bipolar & High-Power Stage (±10V, V\_PWR)** | TPS5430 inverter, 2× TPS54302 buck, V\_PWR 3A buck stage, OPA2544 dual power op-amp, MCP4251, 3× INA219/INA226 | \$10.75 |
| **AFE, AWG, Protected DIO & BIST** | OPA2350, LMH6643, 2× 74HC4051 muxes, SN74LVC4T245 (DIO 0–3 SWD/HS) + TXS0108E (DIO 4–7), BAT54S arrays, 0603 PTCs, REF3025 + TMUX1108 + 10k 0.1% BIST | \$6.85 |
| **Connectors & Fabrication** | 4× PCB-mount BNCs, 5× 4 mm shrouded bananas, 2×6 box header, ~140–160×90–100 mm 4L PCB + FR4 end-plates + extruded Al enclosure | \$6.80+ |
| **Total Estimated Cost per Unit** | *(Realistic Qty 25 PCBA w/ 30W `URB2424YMD-30WR3`, 5V-USB aux iso supply, 8 MB QSPI, CMSIS-DAP & BIST; drops to **~\$49.65** with drop-in 15W `URB2424YMD-15WR3`)* | **~\$54.65** |

## **8\. Next Steps & Bring-Up Roadmap (Dec 2026 – Feb 2027\)**

* **December 2026 – January 2027:**  
  * Initialize repository pairing Zephyr RTOS with upstream Pigweed submodules.  
  * Construct a `native_sim` host target implementing mock instances of `ScopeService` and `AwgService` to enable UI parallel development.  
  * Develop the `pw_web` TypeScript/WebGL oscilloscope display layer, integrating educational features such as automatic measurement chips, FFT spectral view, and guided Morse code decoders.  
  * Finalize the KiCad schematic and layout. Validate the 100-pin MCX N947 signal map inside MCUXpresso Config Tools, ensuring that pin multiplexing does not incur pin conflicts between the SmartDMA ADC capture bus, USB1 PHY, and hardware timers.  
* **February 2027 (FRDM-MCXN947 Hardware Arrival):**  
  * Execute board bring-up on the NXP FRDM-MCXN947 evaluation platform.  
  * Verify the Zephyr High-Speed USB driver (`udc-mcux-ehci`) achieving sustained \> 35 MB/s data streaming into the WebUSB browser client.  
  * Wire an external AD9288 evaluation breakout to the FRDM board to validate SmartDMA and FlexIO parallel byte ingest into circular DMA memory buffers.  
  * Complete full DRC checks on the production 4-layer PCB and release the first batch of 25 fully assembled prototypes to JLCPCB.

## **9\. Self-Test (BIST) & Self-Calibration Architecture**

Adding built-in self-test (BIST) and self-calibration adds roughly \$1.50 to \$2.00 per unit in BOM cost by adding a precision voltage reference, an internal calibration mux, and a golden reference resistor, leveraging the existing DACs, INA219 sensors, and AD9288 ADCs.

| Addition | Recommended Part | Purpose | Est. Cost |
| :---- | :---- | :---- | :---- |
| **Precision Voltage Reference** | REF3025 or LM4040-2.5 (0.1%, low drift) | Golden standard for calibrating Scope ADCs, DMM voltmeter, and V+/V- rails without an external multimeter | \~\$0.60 |
| **Internal Calibration Mux** | 1× 74HC4053 or TMUX1108 (low-leakage analog switch) | Internally routes GND\_ISO, 2.500V ref, AWG1/AWG2, or scaled V+/V- directly into CH1, CH2, and DMM | \~\$0.35 |
| **Precision Reference Resistor** | 1× 10.00 kΩ (0.1%, 25 ppm) | Golden load for calibrating DMM auto-ranging Ohm dividers and 50 Ω AWG output impedance | \~\$0.20 |
| **Internal Loopback Paths** | PCB traces \+ 1 kΩ isolation resistors | Connects AWG1 → CH1, AWG2 → CH2, and DIO0 → DIO1 for automated frequency/timing checks | \~\$0.05 |
| **Non-Volatile Cal Storage** | Internal MCX N947 Flash (NVS / LittleFS partition) | Stores CRC-protected per-board calibration offsets, gain slopes, and flatness tables across reboots | \$0.00 |

### **Subsystem Self-Test & Self-Calibration Coverage**

* **Oscilloscope (CH1, CH2) & DMM Voltmeter:** Zero/offset calibration via GND\_ISO at 1x and 10x gain; gain calibration via 2.500V reference (turns 1% divider resistors into ~0.1% software-calibrated accuracy); AC flatness verification via internal 12-bit DAC sine sweep (100 Hz – 200 kHz) plus a FlexPWM (`PWM0_A0`) square-wave step/harmonic check for high-frequency response (no external DDS/DAC needed).  
* **AWG (AWG1, AWG2):** Uses calibrated CH1/CH2 inputs to measure and store DC offset and gain correction tuples across each DAC's output range.  
* **Bipolar & High-Power Supply (V+, V-, V\_PWR):** Routes scaled V+/V- and V\_PWR into calibrated DMM ADC0 or reads INA219/INA226 bus voltages while sweeping the MCP4251 digipot/DAC setpoints (including V\_PWR from 1.0V to 18.0V); includes an optional N-FET-switched 100 Ω internal test load (verifies \~50 mA draw at \+5.0V), confirms 300 mA foldback on bipolar rails, and verifies dynamic USB-C PD current-limit foldback up to 2.5A.  
* **Digital I/O & Logic Analyzer (DIO 0–7):** Walking-1/walking-0 check through the TXS0108E to detect damaged 220 Ω PTC polyfuses or shorts; verifies level-shifting across 1.8V, 3.3V, and 5V VREF\_OUT steps.  
* **DMM Ohmmeter (DMM V/Ω):** Switches the internal 10.00 kΩ (0.1%) reference resistor onto the measurement node to calibrate excitation current and divider slope.

### **Software & RPC Integration (`CalibrationService`)**

* `RunSelfTest()` → returns pass/fail bitmask (`scope_offset_ok`, `ref_2v5_ok`, `psu_plus_ok`, `psu_minus_ok`, `dio_loopback_ok`, `awg_loopback_ok`) plus measured vs. expected values.  
* `RunSelfCalibration()` → executes full zero/gain/AWG/PSU sweep and persists a CRC-protected struct to Zephyr settings/NVS flash.  
* Supports both a \<2-second classroom pre-flight check via the WebUI/Rust app and automated end-of-line acceptance testing for the Qty 25 JLCPCB production batch.

## **10\. Flashing, Bootloader & Firmware Update Architecture**

* **Dual-Path Power Guarantee:** Because the aux 2W isolated logic supply (`MP2315GJ + B0505S-2WR3`) operates down to `4.5V VBUS`, blank-chip ROM ISP, `FirmwareService` RPC updates, and USB Mass Storage (MSC) staging all work on **any 5V laptop or Chromebook USB port** without requiring a USB-PD charger.
* **Tier 1 — Internal SWD / Factory Bring-Up:** 10-pin (1.27 mm) ARM CoreSight SWD header footprint + `$0`-BOM **Tag-Connect `TC2030-CTX-NL`** pogo pads (`VTref`, `SWDIO`, `SWCLK`, `nRESET`, `PIO0_6`, `GND_ISO`) on the isolated side. `CMPA`/PFR debug security stays unlocked so students and instructors can freely debug or recover boards.
* **Tier 2 — Built-In NXP ROM Bootloader (`ISP` over `USB1` USB-HID `0x1FC9:0x014F`):** Entered by holding the recessed rear `ISP` button (`PIO0_6` `ISPMODE_N`, `10 kΩ` pull-up + ESD) while plugging in USB-C. Works even on blank or corrupted Flash via NXP `blhost`/`spsdk` or browser **WebHID** (zero drivers/probes).
* **Tier 3 — Normal Field Updates (`MCUboot` A/B + `FirmwareService` over `pw_rpc` + 8 MB `W25Q64` QSPI USB MSC Mode):**
  * **Internal 2 MB Dual-Bank Partitioning:** `boot_partition` (`64 KB`, Bank 0), `slot0_partition` (`960 KB`, Bank 0), `slot1_partition` (`960 KB`, Bank 1 — enabling zero-stall Read-While-Write streaming), `storage_partition` (`64 KB`, Bank 1 — CRC-32 NVS calibration untouched by swaps).
  * **Zero-Extra-Endpoint RPC OTA (`FirmwareService`):** Streams signed MCUboot images over existing `IF0` WebUSB Bulk (`pw_rpc`) directly from `host/web/`, `nb-app`, or `nb fw update` in < 0.5 s, with automatic MCUboot rollback unless the new image confirms boot health (`ConfirmImage`).
  * **8 MB `W25Q64JVSSIQ` QSPI (`FLEXSPI0_A`, pin-identical to `FRDM-MCXN947`) USB MSC Staging Mode:** Calling `EnterMassStorageMode()` (or holding the rear button at boot) re-enumerates `USB1` as a standalone `NEARLYBENCH` USB flash drive; dropping a signed `.bin`/`.uf2` stages it in QSPI, verifies CRC/header, copies to `slot1_partition`, and reboots into MCUboot A/B swap. QSPI also stores deep offline captures and backup calibration.

## **11\. Future Platform Evolution: WCH CH32H417 (USB 3.0 + Built-In 10/100M Ethernet)**

Alongside the isolated MCX N947 baseline, NearlyBench actively supports and prototypes on the **WCH CH32H417QEU6** (dual-core RISC-V: `480 MHz` QingKe V5F + `120 MHz` QingKe V3F, 960 KB Flash, ~1 MB SRAM, 5 Gbps `USBSS` USB 3.0, 480 Mbps `USBHS`, integrated USB-C PD, 10-bit `20 MSPS` `HSADC`, 32-bit `UHSIF`, and **integrated 10/100M Ethernet MAC + PHY**). Physical bring-up is already live on the **MuseLab `nanoCH32H417`** dev board (`make fw-ch32h417`, `make flash-ch32h417`, `make verify-ch32h417-hw`).

* **Rev1 Scope ADC Architecture (Locked) & Rev2/Pro `J_EXT_ADC` Expansion Header (`\$0` BOM):** Rev1 locks scope acquisition to the CH32H417's **internal 10-bit `20 MSPS` `HSADC0` + dual simultaneous 12-bit `ADC1`/`ADC2`** (already verified live on `nanoCH32H417`) to hit the **~\$29.90** Qty 25 BOM target ([`hardware/bom/bom_qty25.csv`](../hardware/bom/bom_qty25.csv)). For Rev2/Pro bring-up (40–125 MSPS external dual 8-bit `AD9288` or 12-bit `AD9226` dev board), Rev1 includes an unpopulated (**DNP, \$0 BOM**) **50-mil (`1.27 mm`) `2×14` expansion header (`J_EXT_ADC`)** routing the audited conflict-free 16-bit `UHSIF` slice (`PD10–PD15`, `PF0–PF2`, `PC6–PC9`, `PA13–PA15`), `PD9` (`CLKREMAP3` `ADC_CLK_OUT` with `22–33 Ω` series damping footprint), `UHSIF_WR_RDY`, `SPI3` (`PC10`/`PC12`/`PE11`), and DNP-0 Ω-isolated post-`OPA2350` taps (`CH1_BUF_TAP`/`CH2_BUF_TAP`) — see full QFN-128 pinout & conflict audit in [`docs/PINOUT_CH32H417.md`](PINOUT_CH32H417.md).
* **USB 3.0 SuperSpeed (5 Gbps `USBSS`):** Eliminates the USB 2.0 ~35–42 MB/s streaming bottleneck, enabling continuous high-rate streaming directly to host RAM (non-isolated when using USB 3.0). See [`docs/SCHEMATIC_CHECKLIST_CH32H417.md`](SCHEMATIC_CHECKLIST_CH32H417.md) for `USB1` 90 Ω differential routing and Pin 1 `VBUS` safety rules.
* **Cost-Optimized 10/100M Ethernet (Option 1 — Locked In):** Uses the CH32H417's **built-in 10/100M Ethernet MAC + PHY** (Auto-MDIX, HW TCP/UDP/IP checksum offload, IEEE-1588 PTP, and factory-programmed unique MAC address) paired with a single RJ45 MagJack (e.g., HanRun `HR911105A` or PoE-tap variant, **~\$1.20–\$1.50 BOM**, 4 differential pins `MDIT_P/N`, `MDIR_P/N`, zero external PHY IC).
  * **Free 1.5 kV Galvanic Isolation over LAN:** Standard RJ45 magnetics provide **1500 Vrms galvanic isolation** on the data link, recovering full floating-bench isolation on the CH32H417 architecture whenever powered from an isolated 24V adapter or future PoE+ (`802.3at`, 25.5W) daughterboard.
  * **Zero-Rework Network Protocol Parity:** Reuses the exact TCP socket map already supported by `nearlybench-core`, `nb`, `nb-app`, `nb-agent`, PulseView, and `host/web`:
    * TCP `:4441` — Pigweed `pw_rpc` / `pw_hdlc` (direct CLI, desktop app, AI MCP agent)
    * TCP `:4442` — SUMP Logic Analyzer (PulseView / sigrok)
    * TCP `:4443` — Bus Pirate VT100 CLI
    * HTTP/WebSocket `:8080` — Browser WebGL2 UI (`host/web`) + AI REST API (zero-driver school Chromebooks/tablets)
    * mDNS (`nearlybench-XXXX.local`) — Zero-config classroom LAN discovery (plus optional future SCPI/LXI `:5025`)
  * **Dual-Core Offload & Dev-Board Testability:** Zephyr's Ethernet/TCP stack can run on the V3F core (or V5F with ETH DMA) without perturbing real-time V5F scope/AWG timing, and can be verified immediately on the **on-board `HR911105A` RJ45 MagJack (`J11`)** of the MuseLab `nanoCH32H417` (`MDIT_P/N`, `MDIR_P/N`, `LED0=PF2`, `LED1=PF0`, zero extra breakout hardware required).
* **Signal Integrity Watchlist (Measured on `nanoCH32H417` — Must Verify Before PCB Freeze):** Floating `PC0` (`HSADC0`, `20 MSPS`) on the QFN-128 bottom edge intermittently coupled `~0.18–0.32 Vpp` (`~99 LSB`) `~25 µs` bursts during 500 ms Ethernet PHY/MDIO polls (`MDIT±/MDIR±` share the same package edge and `nanoCH32H417` ties `VDD33`/`VDD_3.3A`/`VREFP` via `0 Ω` resistors). See **Section 4 (`SI-01`)** of [`docs/HARDWARE_DIAGRAMS.md`](HARDWARE_DIAGRAMS.md) for the low-impedance pre-freeze bench test and mandatory Rev1 KiCad mitigations (dedicated `3.3VA` LDO + ferrite bead, low-Z AFE RC charge-bucket <3 mm from pin, GND guard traces away from pins 12–15, and optional MDIO gating during `20 MSPS` bursts).
