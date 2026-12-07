# Source this to cross-compile a prototype for native Windows on Arm:
#   source prototypes/windows-env.sh
#   cargo build --release --target aarch64-pc-windows-gnullvm
# Toolchain: llvm-mingw 20261202 (ucrt, aarch64 Linux host) in ~/.local/opt.
# The .exe runs on Windows 11 on Arm with the real GPU (DX12/DX11), no MSVC needed.
LLVM_MINGW="$HOME/.local/opt/llvm-mingw-20261202-ucrt-ubuntu-22.04-aarch64"
export PATH="$HOME/.cargo/bin:$LLVM_MINGW/bin:$PATH"
export CARGO_TARGET_AARCH64_PC_WINDOWS_GNULLVM_LINKER="$LLVM_MINGW/bin/aarch64-w64-mingw32-clang"
export CC_aarch64_pc_windows_gnullvm="$LLVM_MINGW/bin/aarch64-w64-mingw32-clang"
export CXX_aarch64_pc_windows_gnullvm="$LLVM_MINGW/bin/aarch64-w64-mingw32-clang++"
export AR_aarch64_pc_windows_gnullvm="$LLVM_MINGW/bin/llvm-ar"
export RC_aarch64_pc_windows_gnullvm="$LLVM_MINGW/bin/aarch64-w64-mingw32-windres"
# Windows-side folder where .exe files are copied to run (WSL paths can't hold DLL search well).
export TURING_WIN_DIR="/mnt/c/Users/oap17/TuringPrototypes"
# Checked 7 Dec 2026: a wgpu 27 test .exe built this way lists, on Windows,
#   Vulkan / Dx12 / Gl: NVIDIA RTX Spark N1X (6144-core Blackwell RTX GPU)
# Run from WSL: copy the .exe into $TURING_WIN_DIR and run it there (WSL interop starts it on the Windows desktop).
# If a C++ dependency wants libc++.dll / libunwind.dll, copy them from $LLVM_MINGW/aarch64-w64-mingw32/bin next to the .exe.
