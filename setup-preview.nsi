Unicode true
!include "MUI2.nsh"
!include "FileFunc.nsh"
!include "LogicLib.nsh"
Name "Rustle Preview"
OutFile "..\Rustle-Setup-x64.exe"
InstallDir "$LOCALAPPDATA\Programs\Rustle Preview"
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
 ; An AI app may keep a Rustle of its own running. A file in use cannot be written, but moved.
 Delete "$INSTDIR\old-*.tmp"
 System::Call 'kernel32::GetTickCount() i .r5'
 Rename "$INSTDIR\Rustle.exe" "$INSTDIR\old-$5-a.tmp"
 Rename "$INSTDIR\libportaudio64bit.dll" "$INSTDIR\old-$5-b.tmp"
 File /oname=Rustle.exe "..\Rustle.exe"
 Delete "$INSTDIR\old-*.tmp"
 File /oname=RustleCrab.ico "rustle.ico"
 File "libportaudio64bit.dll"
 File "PortAudio-License.txt"
 File "README.md"
 File "Licenses.txt"
 WriteUninstaller "$INSTDIR\Uninstall.exe"
 ${GetParameters} $0
 ClearErrors
 ${GetOptions} $0 "/PORTABLE" $1
 ${IfNot} ${Errors}
 FileOpen $2 "$INSTDIR\portable.ini" w
 FileClose $2
 Goto done
 ${EndIf}
 CreateShortcut "$SMPROGRAMS\Rustle Preview.lnk" "$INSTDIR\Rustle.exe" "" "$INSTDIR\RustleCrab.ico" 0
 CreateShortcut "$DESKTOP\Rustle Preview.lnk" "$INSTDIR\Rustle.exe" "" "$INSTDIR\RustleCrab.ico" 0
 WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\RustlePreview" "DisplayName" "Rustle Preview"
 WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\RustlePreview" "DisplayVersion" "${VERSION}"
 WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\RustlePreview" "UninstallString" '"$INSTDIR\Uninstall.exe"'
done:
SectionEnd
Section "Uninstall"
 IfFileExists "$INSTDIR\portable.ini" portable normal
 normal:
 Delete "$SMPROGRAMS\Rustle Preview.lnk"
 Delete "$DESKTOP\Rustle Preview.lnk"
 DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\RustlePreview"
 portable:
 Delete "$INSTDIR\old-*.tmp"
 Delete "$INSTDIR\Rustle.exe"
 Delete "$INSTDIR\RustleCrab.ico"
 Delete "$INSTDIR\libportaudio64bit.dll"
 Delete "$INSTDIR\PortAudio-License.txt"
 Delete "$INSTDIR\README.md"
 Delete "$INSTDIR\Licenses.txt"
 Delete "$INSTDIR\Uninstall.exe"
 Delete "$INSTDIR\portable.ini"
 RMDir "$INSTDIR"
SectionEnd
