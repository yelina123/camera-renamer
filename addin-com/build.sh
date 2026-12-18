#!/usr/bin/env bash
# 编译原生 COM 加载项（x64 + x86）
# 依赖：gcc-mingw-w64-x86-64 gcc-mingw-w64-i686
set -euo pipefail
cd "$(dirname "$0")"
mkdir -p out
LIBS="-lole32 -loleaut32 -luser32 -ladvapi32 -lshell32 -lgdi32"
CFLAGS="-O2 -Wall -Wextra -Wno-unused-parameter -finput-charset=UTF-8 -Wl,--kill-at"

x86_64-w64-mingw32-gcc $CFLAGS -shared -o out/CameraRenamerAddIn64.dll CameraRenamerAddIn.c $LIBS
i686-w64-mingw32-gcc   $CFLAGS -shared -o out/CameraRenamerAddIn32.dll CameraRenamerAddIn.c $LIBS

x86_64-w64-mingw32-objdump -p out/CameraRenamerAddIn64.dll | grep -E "Dll(GetClassObject|CanUnloadNow|RegisterServer)" || true
ls -l out/CameraRenamerAddIn64.dll out/CameraRenamerAddIn32.dll
