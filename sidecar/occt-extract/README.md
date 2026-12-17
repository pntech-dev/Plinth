# occt-extract (OpenCascade STEP Tessellator)

C++17 CLI extractor invoked by `plinth-cad-import.exe` to parse `.step`/`.stp` assemblies via OpenCascade (`STEPCAFControl_Reader` + `BRepMesh_IncrementalMesh`) and emit `OCCTRAW1` binary geometry.

## Build on Windows (x64) with vcpkg

```powershell
# 1. Install OpenCascade via vcpkg
vcpkg install opencascade:x64-windows

# 2. Configure & build Release
cmake -B build -S . -DCMAKE_TOOLCHAIN_FILE=C:\vcpkg\scripts\buildsystems\vcpkg.cmake
cmake --build build --config Release
```

Place `occt-extract.exe` and the OpenCascade runtime DLLs next to `plinth-cad-import.exe` and `plinth.exe`.
