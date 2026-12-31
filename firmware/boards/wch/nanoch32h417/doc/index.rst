.. zephyr:board:: nanoch32h417

Overview
********

The MuseLab **nanoCH32H417** is an open-source development board based on the
WCH ``CH32H417QEU6`` (QFN-128) heterogeneous dual-core RISC-V microcontroller:

* **QingKe V3F** boot/real-time core (hart 0, 144 MHz)
* **QingKe V5F** application core (hart 1, 480 MHz)
* On-board **WCH-LinkE** debugger & USB-UART bridge (``USART1`` on ``PA9``/``PA10``)
* Native **5 Gbps USB 3.0 SuperSpeed (USBSS)** + USB 2.0 OTG/PD, 100M Ethernet, MicroSD

Pinout (Verified Against ``nanoCH32H417-v1.0.pdf``)
***************************************************

* **HSE Crystal (X2):** 25 MHz
* **WCH-LinkE UART (Console / RPC):** ``USART1`` — ``PA9`` TX (AF7, ``SB4``), ``PA10`` RX (AF7, ``SB3``)
* **LEDs:** ``led0`` = Green ``D2`` (``PC2``, active low), ``led1`` = Blue ``D1`` (``PC3``, active low)
* **Analog Breakout (`J10`):** ``PA4`` (``DAC1``/``ADC4``), ``PA5`` (``DAC2``/``ADC5``), ``PC0``–``PC3``/``PF8``–``PF10`` (20 MSPS 10-bit ``HSADC``)

Building & Flashing Dual-Core Merged Image
******************************************

.. code-block:: console

   $ make fw-ch32h417

This builds both the ``V3F`` waker (``0x00000000``) and ``V5F`` application
(``0x08010000``) and merges them into ``firmware/build-ch32h417/nanoch32h417_dual.bin``.
Flash in a single operation via WCH OpenOCD (on-board WCH-LinkE):

.. code-block:: console

   $ openocd -f firmware/boards/wch/nanoch32h417/support/openocd.cfg \
       -c init -c halt \
       -c "program firmware/build-ch32h417/nanoch32h417_dual.bin 0x00000000 verify" \
       -c reset -c shutdown
