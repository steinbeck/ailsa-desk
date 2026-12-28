# Sourced: sets EXE and APP for the installed package of shell $1.
if [ "$1" = tauri ]; then APP="Spike Tauri"; else APP="Spike Electron"; fi
case "$RUNNER_OS-$1" in
macOS-electron) EXE="/Applications/Spike Electron.app/Contents/MacOS/Spike Electron" ;;
macOS-tauri) EXE="/Applications/Spike Tauri.app/Contents/MacOS/spike-tauri" ;;
Windows-electron) EXE=$(cygpath -m "$LOCALAPPDATA")/Programs/spike-electron/"Spike Electron.exe" ;;
Windows-tauri) EXE=$(cygpath -m "$LOCALAPPDATA")/"Spike Tauri"/spike-tauri.exe ;;
Linux-electron) EXE="/opt/Spike Electron/spike-electron" ;;
Linux-tauri) EXE=/usr/bin/spike-tauri ;;
esac
