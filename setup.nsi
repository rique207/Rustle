Unicode true
!include "MUI2.nsh"
!include "FileFunc.nsh"
!include "LogicLib.nsh"
Name "Rustle"
OutFile "..\Rustle-Setup-x64.exe"
InstallDir "$LOCALAPPDATA\Programs\Rustle"
RequestExecutionLevel user
SetCompressor /SOLID lzma
!define MUI_ICON "rustle.ico"
!define MUI_UNICON "rustle.ico"
!define MUI_FINISHPAGE_RUN "$INSTDIR\Rustle.exe"
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"
Section
 SetOutPath "$INSTDIR"
 ${GetParameters} $0
 ClearErrors
 ${GetOptions} $0 "/UPDATE" $1
 ${IfNot} ${Errors}
 Sleep 2200
 ${EndIf}
 File /oname=Rustle.exe "..\Rustle.exe"
 File /oname=RustleCrab.ico "rustle.ico"
 File "Paper Lanterns.rustle"
 File "README.md"
 File "Licenses.txt"
 File "libportaudio64bit.dll"
 File "PortAudio-License.txt"
 WriteUninstaller "$INSTDIR\Uninstall.exe"
 ClearErrors
 ${GetOptions} $0 "/PORTABLE" $1
 ${IfNot} ${Errors}
 FileOpen $2 "$INSTDIR\portable.ini" w
 FileClose $2
 Goto done
 ${EndIf}
 CreateShortcut "$SMPROGRAMS\Rustle.lnk" "$INSTDIR\Rustle.exe" "" "$INSTDIR\RustleCrab.ico" 0
 CreateShortcut "$DESKTOP\Rustle.lnk" "$INSTDIR\Rustle.exe" "" "$INSTDIR\RustleCrab.ico" 0
 WriteRegStr HKCU "Software\Classes\.rustle" "" "Rustle.Project"
 WriteRegStr HKCU "Software\Classes\Rustle.Project" "" "Rustle Project"
 WriteRegStr HKCU "Software\Classes\Rustle.Project\DefaultIcon" "" "$INSTDIR\Rustle.exe,0"
 WriteRegStr HKCU "Software\Classes\Rustle.Project\shell\open\command" "" '"$INSTDIR\Rustle.exe" "%1"'
 WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Rustle" "DisplayName" "Rustle"
 WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Rustle" "DisplayVersion" "${VERSION}"
 WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Rustle" "DisplayIcon" "$INSTDIR\Rustle.exe"
 WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Rustle" "UninstallString" '"$INSTDIR\Uninstall.exe"'
 ClearErrors
 ${GetOptions} $0 "/UPDATE" $1
 ${IfNot} ${Errors}
 Exec '"$INSTDIR\Rustle.exe"'
 ${EndIf}
done:
SectionEnd
Section "Uninstall"
 Delete "$INSTDIR\Rustle.exe"
 Delete "$INSTDIR\RustleCrab.ico"
 Delete "$INSTDIR\Neon.rustle"
 Delete "$INSTDIR\Paper Lanterns.rustle"
 Delete "$INSTDIR\README.md"
 Delete "$INSTDIR\Licenses.txt"
 Delete "$INSTDIR\libportaudio64bit.dll"
 Delete "$INSTDIR\PortAudio-License.txt"
 Delete "$INSTDIR\Uninstall.exe"
 IfFileExists "$INSTDIR\portable.ini" 0 normal
 Delete "$INSTDIR\portable.ini"
 RMDir "$INSTDIR"
 Goto finish
 normal:
 Delete "$SMPROGRAMS\Rustle.lnk"
 Delete "$DESKTOP\Rustle.lnk"
 RMDir "$INSTDIR"
 DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Rustle"
 DeleteRegKey HKCU "Software\Classes\Rustle.Project"
 ReadRegStr $0 HKCU "Software\Classes\.rustle" ""
 StrCmp $0 "Rustle.Project" 0 +2
 DeleteRegKey HKCU "Software\Classes\.rustle"
 finish:
SectionEnd

