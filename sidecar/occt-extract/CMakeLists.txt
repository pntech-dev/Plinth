cmake_minimum_required(VERSION 3.20)
project(occt-extract LANGUAGES CXX)

set(CMAKE_CXX_STANDARD 17)
set(CMAKE_CXX_STANDARD_REQUIRED ON)

find_package(OpenCASCADE REQUIRED)

add_executable(occt-extract src/main.cpp)

target_include_directories(occt-extract PRIVATE ${OpenCASCADE_INCLUDE_DIR})
target_link_libraries(occt-extract PRIVATE
    TKernel
    TKMath
    TKBRep
    TKGeomBase
    TKGeomAlgo
    TKTopAlgo
    TKMesh
    TKLCAF
    TKCAF
    TKXCAF
    TKXSBase
)

if(TARGET TKDESTEP)
    target_link_libraries(occt-extract PRIVATE TKDE TKDESTEP)
else()
    target_link_libraries(occt-extract PRIVATE
        TKSTEPBase
        TKSTEPAttr
        TKSTEP209
        TKSTEP
        TKXDESTEP
    )
endif()
