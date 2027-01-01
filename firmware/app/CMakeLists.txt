# Copyright 2026 NearlyBench Contributors
# SPDX-License-Identifier: Apache-2.0

cmake_minimum_required(VERSION 3.20.0)

# Ensure PW_ROOT points to our Pigweed checkout
if(NOT DEFINED ENV{PW_ROOT})
  set(ENV{PW_ROOT} "${CMAKE_CURRENT_SOURCE_DIR}/../deps/pigweed")
endif()

# Point Pigweed's nanopb integration at Zephyr's nanopb module & unify Python proto output dir
set(dir_pw_third_party_nanopb "${CMAKE_CURRENT_SOURCE_DIR}/../modules/lib/nanopb" CACHE PATH "" FORCE)
set(pw_protobuf_compiler_PYTHON_OUT_DIR "${CMAKE_BINARY_DIR}/pw_python_protos" CACHE PATH "" FORCE)

# Discover out-of-tree boards (e.g. MuseLab nanoCH32H417 in firmware/boards/wch/)
list(APPEND BOARD_ROOT "${CMAKE_CURRENT_SOURCE_DIR}/..")

find_package(Zephyr REQUIRED HINTS $ENV{ZEPHYR_BASE})
project(nearlybench_firmware LANGUAGES C CXX)

# Increase Pigweed RPC encoding buffer to hold full dual-channel 512-sample ScopeFrames
zephyr_compile_definitions(PW_RPC_ENCODING_BUFFER_SIZE_BYTES=2048)

include($ENV{PW_ROOT}/pw_build/pigweed.cmake)
include($ENV{PW_ROOT}/pw_protobuf_compiler/proto.cmake)

set(NB_PROTO_DIR "${CMAKE_CURRENT_SOURCE_DIR}/../../proto")

pw_proto_library(nearlybench_protos
  STRIP_PREFIX "${NB_PROTO_DIR}"
  SOURCES
    "${NB_PROTO_DIR}/lab_instrument.proto"
    "${NB_PROTO_DIR}/sim_bench.proto"
  INPUTS
    "${NB_PROTO_DIR}/lab_instrument.options"
    "${NB_PROTO_DIR}/sim_bench.options"
)

target_include_directories(app PRIVATE
  "${CMAKE_CURRENT_SOURCE_DIR}/src"
)

target_sources(app PRIVATE
  src/main.cpp
  src/hal/gpio_bist.cpp
  src/hal/scope_trigger.cpp
  src/rpc/rpc_server.cpp
  src/rpc/services.cpp
  src/storage/cal_storage.cpp
)

if(CONFIG_NEARLYBENCH_HAL_SIM)
  target_sources(app PRIVATE src/hal/nb_hal_sim.cpp)
elseif(CONFIG_NEARLYBENCH_HAL_MCXN947)
  target_sources(app PRIVATE
    src/hal/nb_hal_mcxn947.cpp
    src/hal/drivers/ad9288_flexio.cpp
    src/hal/drivers/husb238_pd.cpp
    src/hal/drivers/ina219_mon.cpp
    src/hal/drivers/mcp4251_psu.cpp
  )
elseif(CONFIG_NEARLYBENCH_HAL_CH32H417)
  target_sources(app PRIVATE
    src/hal/nb_hal_ch32h417.cpp
    src/hal/drivers/ch32h417_analog.cpp
  )
  if(CONFIG_NEARLYBENCH_ETH_CH32H417)
    target_sources(app PRIVATE src/hal/drivers/ch32h417_eth.c)
  endif()
elseif(CONFIG_NEARLYBENCH_HAL_VIRTBUS)
  target_sources(app PRIVATE
    src/hal/nb_hal_mcxn947.cpp
    src/hal/virt_bus.cpp
    src/hal/drivers/ad9288_flexio.cpp
    src/hal/drivers/husb238_pd.cpp
    src/hal/drivers/ina219_mon.cpp
    src/hal/drivers/mcp4251_psu.cpp
  )
endif()

if(CONFIG_NEARLYBENCH_USB_COMPOSITE)
  target_sources(app PRIVATE src/usb/nb_usb_composite.c)
endif()

if(CONFIG_NEARLYBENCH_ENABLE_SUMP)
  target_sources(app PRIVATE src/sump/sump_engine.cpp)
endif()

if(CONFIG_NEARLYBENCH_ENABLE_BUS_PIRATE)
  target_sources(app PRIVATE src/bus_pirate/bp_cli.cpp)
endif()

target_link_libraries(app PRIVATE
  nearlybench_protos.nanopb_rpc
  pw_rpc.nanopb.server_api
  pw_rpc.server
  pw_hdlc.decoder
  pw_hdlc.encoder
  pw_hdlc.default_addresses
  pw_stream
  pw_checksum
)
