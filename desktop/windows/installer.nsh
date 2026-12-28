; Offers the app under "Open with" for spectra, without becoming the usual program for them (OpenWithProgids).
!macro ailsaOpenWith EXT
  WriteRegStr HKCU "Software\Classes\.${EXT}\OpenWithProgids" "AilsaDesk.Spectra" ""
!macroend
!macro ailsaForget EXT
  DeleteRegValue HKCU "Software\Classes\.${EXT}\OpenWithProgids" "AilsaDesk.Spectra"
  DeleteRegKey /ifempty HKCU "Software\Classes\.${EXT}\OpenWithProgids"
  DeleteRegKey /ifempty HKCU "Software\Classes\.${EXT}"
!macroend

!macro customInstall
  WriteRegStr HKCU "Software\Classes\AilsaDesk.Spectra" "" "Spectra"
  WriteRegStr HKCU "Software\Classes\AilsaDesk.Spectra\shell\open\command" "" '"$INSTDIR\${APP_EXECUTABLE_FILENAME}" "%1"'
  !insertmacro ailsaOpenWith "jdx"
  !insertmacro ailsaOpenWith "dx"
  !insertmacro ailsaOpenWith "jcamp"
  !insertmacro ailsaOpenWith "jdf"
  !insertmacro ailsaOpenWith "nmrml"
  !insertmacro ailsaOpenWith "zip"
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
!macroend

!macro customUnInstall
  ; The key of our own ending stays behind otherwise, pointing to nothing.
  DeleteRegKey HKCU "Software\Classes\.ailsadesk"
  DeleteRegKey HKCU "Software\Classes\AilsaDesk.Spectra"
  !insertmacro ailsaForget "jdx"
  !insertmacro ailsaForget "dx"
  !insertmacro ailsaForget "jcamp"
  !insertmacro ailsaForget "jdf"
  !insertmacro ailsaForget "nmrml"
  !insertmacro ailsaForget "zip"
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
!macroend
