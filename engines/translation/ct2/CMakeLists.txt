# CT2 inference worker build (P2 baseline + P3 C ABI host DLL).
# Links the CTranslate2 4.8.2 import library derived from the pinned
# Python wheel (runtime-data/ct2-sdk); models are runtime-data and never
# part of the build.
cmake_minimum_required(VERSION 3.24)
project(ambient_ct2_worker LANGUAGES CXX)

set(CMAKE_CXX_STANDARD 17)
set(CMAKE_CXX_STANDARD_REQUIRED ON)

if(NOT DEFINED ENV{AMBIENT_CT2_SDK})
  message(FATAL_ERROR "AMBIENT_CT2_SDK env var must point to runtime-data/ct2-sdk")
endif()
set(CT2_SDK $ENV{AMBIENT_CT2_SDK})

add_executable(ct2-worker worker.cc)
target_include_directories(ct2-worker PRIVATE "${CT2_SDK}/include" "${CMAKE_CURRENT_SOURCE_DIR}")
target_link_directories(ct2-worker PRIVATE "${CT2_SDK}/lib")
target_link_libraries(ct2-worker PRIVATE ctranslate2)

add_library(ct2-host SHARED ct2host.cpp)
target_include_directories(ct2-host PRIVATE "${CT2_SDK}/include" "${CMAKE_CURRENT_SOURCE_DIR}")
target_link_directories(ct2-host PRIVATE "${CT2_SDK}/lib")
target_link_libraries(ct2-host PRIVATE ctranslate2)
set_target_properties(ct2-host PROPERTIES OUTPUT_NAME "ct2-host")

if(MSVC)
  target_compile_options(ct2-worker PRIVATE /W4 /permissive- /EHsc /utf-8)
  target_compile_options(ct2-host PRIVATE /W4 /permissive- /EHsc /utf-8)
endif()
