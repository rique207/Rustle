Unicode true
!include "MUI2.nsh"
!include "FileFunc.nsh"
!include "LogicLib.nsh"
Name "Rustle"
OutFile "..\Rustle-Setup-x64.exe"
InstallDir "$LOCALAPPDATA\Programs\Rustle"
RequestExecutionLevel user
SetCompressor /SOLID lzma
!define ICON "Rustle-crab-2.ico"
!define MUI_ICON "rustle.ico"
!define MUI_UNICON "rustle.ico"
!define MUI_FINISHPAGE_RUN "$INSTDIR\Rustle.exe"
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"
!macro Redraw PATH
 System::Call 'shell32::SHChangeNotify(i 0x2000, i 0x1005, w "${PATH}", p 0)'
!macroend
Section
 SetOutPath "$INSTDIR"
 ${GetParameters} $0
 ClearErrors
 ${GetOptions} $0 "/UPDATE" $1
 ${IfNot} ${Errors}
 Sleep 2200
 ${EndIf}
 File /oname=Rustle.exe "..\Rustle.exe"
 ; Older shortcuts still point at the first name.
 File /oname=RustleCrab.ico "rustle.ico"
 ; Windows keeps the picture of a path it already knows, so a new icon needs a new name.
 File "/oname=${ICON}" "rustle.ico"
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
 CreateShortcut "$SMPROGRAMS\Rustle.lnk" "$INSTDIR\Rustle.exe" "" "$INSTDIR\${ICON}" 0
 CreateShortcut "$DESKTOP\Rustle.lnk" "$INSTDIR\Rustle.exe" "" "$INSTDIR\${ICON}" 0
 ; Pinned to the taskbar: only a pin that is already there.
 IfFileExists "$QUICKLAUNCH\User Pinned\TaskBar\Rustle.lnk" 0 +2
 CreateShortcut "$QUICKLAUNCH\User Pinned\TaskBar\Rustle.lnk" "$INSTDIR\Rustle.exe" "" "$INSTDIR\${ICON}" 0
 WriteRegStr HKCU "Software\Classes\.rustle" "" "Rustle.Project"
 WriteRegStr HKCU "Software\Classes\Rustle.Project" "" "Rustle Project"
 WriteRegStr HKCU "Software\Classes\Rustle.Project\DefaultIcon" "" "$INSTDIR\${ICON}"
 WriteRegStr HKCU "Software\Classes\Rustle.Project\shell\open\command" "" '"$INSTDIR\Rustle.exe" "%1"'
 WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Rustle" "DisplayName" "Rustle"
 WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Rustle" "DisplayVersion" "${VERSION}"
 WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Rustle" "DisplayIcon" "$INSTDIR\${ICON}"
 WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Rustle" "UninstallString" '"$INSTDIR\Uninstall.exe"'
 ; Everything that shows the icon draws it again: the program, its shortcuts, project files.
 !insertmacro Redraw "$INSTDIR\Rustle.exe"
 !insertmacro Redraw "$SMPROGRAMS\Rustle.lnk"
 !insertmacro Redraw "$DESKTOP\Rustle.lnk"
 !insertmacro Redraw "$QUICKLAUNCH\User Pinned\TaskBar\Rustle.lnk"
 System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0x1000, p 0, p 0)'
 nsExec::Exec '"$WINDIR\Sysnative\ie4uinit.exe" -show'
 Pop $1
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
 Delete "$INSTDIR\${ICON}"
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

