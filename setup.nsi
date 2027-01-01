Unicode true
!include "MUI2.nsh"
!include "FileFunc.nsh"
!include "LogicLib.nsh"
Name "Rustle"
OutFile "..\Rustle-Setup-x64.exe"
InstallDir "$LOCALAPPDATA\Programs\Rustle"
RequestExecutionLevel user
SetCompressor /SOLID lzma
; Windows keeps the picture of a path it already knows. With the version in its name the icon
; is a new file in every update, and a changed one always shows.
!define ICON "Rustle-${VERSION}.ico"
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
; Somebody opened this file: Rustle itself draws the window and calls this file again with /S.
; If it cannot, the plain pages below do the work.
Function .onInit
 IfSilent done
 InitPluginsDir
 SetOutPath "$PLUGINSDIR"
 File /oname=Rustle.exe "..\Rustle.exe"
 File "libportaudio64bit.dll"
 ClearErrors
 ExecWait '"$PLUGINSDIR\Rustle.exe" --setup "$EXEPATH"' $0
 IfErrors plain
 SetOutPath "$TEMP"
 StrCmp $0 "0" 0 plain
 Quit
 plain:
 SetOutPath "$TEMP"
 done:
FunctionEnd
Section
 SetOutPath "$INSTDIR"
 ${GetParameters} $0
 ClearErrors
 ${GetOptions} $0 "/UPDATE" $1
 ${IfNot} ${Errors}
 Sleep 2200
 ${EndIf}
 ; An AI app may keep a Rustle of its own running. A file in use cannot be written, but moved.
 Delete "$INSTDIR\old-*.tmp"
 System::Call 'kernel32::GetTickCount() i .r5'
 Rename "$INSTDIR\Rustle.exe" "$INSTDIR\old-$5-a.tmp"
 Rename "$INSTDIR\libportaudio64bit.dll" "$INSTDIR\old-$5-b.tmp"
 File /oname=Rustle.exe "..\Rustle.exe"
 Delete "$INSTDIR\old-*.tmp"
 ; Older shortcuts still point at the first name.
 File /oname=RustleCrab.ico "rustle.ico"
 Delete "$INSTDIR\Rustle-*.ico"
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
 FindFirst $3 $4 "$QUICKLAUNCH\User Pinned\TaskBar\Rustle*.lnk"
 ${DoWhile} $4 != ""
 ${If} $4 == "Rustle.lnk"
 ${OrIf} $4 == "Rustle (2).lnk"
 CreateShortcut "$QUICKLAUNCH\User Pinned\TaskBar\$4" "$INSTDIR\Rustle.exe" "" "$INSTDIR\${ICON}" 0
 !insertmacro Redraw "$QUICKLAUNCH\User Pinned\TaskBar\$4"
 ${EndIf}
 FindNext $3 $4
 ${Loop}
 FindClose $3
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
 Delete "$INSTDIR\old-*.tmp"
 Delete "$INSTDIR\Rustle.exe"
 Delete "$INSTDIR\RustleCrab.ico"
 Delete "$INSTDIR\Rustle-*.ico"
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

