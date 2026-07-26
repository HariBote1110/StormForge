; NSIS installer script for StormForge Native (Windows).
;
; This file must keep its UTF-8 BOM: makensis reads source files using the
; system ACP (not UTF-8) when no BOM is present, which corrupts the Japanese
; text below. Do not strip the BOM.
;
; Per-user, no-admin install: RequestExecutionLevel user avoids a UAC prompt
; entirely, which combined with an unsigned binary already means one
; SmartScreen prompt at first run - we don't want to stack a UAC prompt on
; top of that too.
;
; User data (%APPDATA%\stormforge and %APPDATA%\StormForge) is intentionally
; left untouched by both install and uninstall: it is shared with the
; Electron build of StormForge (see stormforge_core::store::electron_store_path),
; so deleting it here would silently break the other build's saved MOD/
; playlist state.

Unicode true

!include "MUI2.nsh"
!include "FileFunc.nsh"
!include "LogicLib.nsh"

; ---------------------------------------------------------------------------
; Configurable inputs - override at build time with e.g.
;   makensis /DVERSION=0.3.0 /DOUTFILE=...\StormForge-Native-0.3.0-windows-setup.exe installer.nsi
; ---------------------------------------------------------------------------
!ifndef VERSION
  !define VERSION "0.0.0"
!endif
!ifndef OUTFILE
  !define OUTFILE "StormForge-Native-${VERSION}-windows-setup.exe"
!endif
!ifndef BINARY_PATH
  !define BINARY_PATH "..\target\release\stormforge-native.exe"
!endif
!ifndef ICON_PATH
  !define ICON_PATH "..\..\build\icon.ico"
!endif
!ifndef LICENSE_PATH
  !define LICENSE_PATH "..\..\LICENSE"
!endif

!define APP_NAME "StormForge Native"
!define COMPANY_NAME "HariBote1110"
!define UNINSTALL_REG_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\StormForgeNative"

Name "${APP_NAME}"
OutFile "${OUTFILE}"
; Per-user install directory under %LOCALAPPDATA% - no admin rights required.
InstallDir "$LOCALAPPDATA\Programs\${APP_NAME}"
InstallDirRegKey HKCU "Software\${APP_NAME}" "InstallDir"
RequestExecutionLevel user

; ---------------------------------------------------------------------------
; UI
; ---------------------------------------------------------------------------
!define MUI_ABORTWARNING
!define MUI_ICON "${ICON_PATH}"
!define MUI_UNICON "${ICON_PATH}"

Var DesktopShortcutState
; Dedicated Vars for the dialog/checkbox handles: $0-$9 are NSIS scratch
; registers that can be clobbered by MUI/nsDialogs macros inserted between
; Create and Leave, so a plain scratch register cannot be trusted to survive.
Var DesktopShortcutDialog
Var DesktopShortcutCheckbox

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_LICENSE "${LICENSE_PATH}"
!insertmacro MUI_PAGE_DIRECTORY
Page custom DesktopShortcutPageCreate DesktopShortcutPageLeave
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_WELCOME
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_UNPAGE_FINISH

; Japanese first so it is the default language shown to the installer.
!insertmacro MUI_LANGUAGE "Japanese"
!insertmacro MUI_LANGUAGE "English"

; ---------------------------------------------------------------------------
; Desktop shortcut opt-in checkbox (simple custom page via nsDialogs)
; ---------------------------------------------------------------------------
!include "nsDialogs.nsh"

Function DesktopShortcutPageCreate
    nsDialogs::Create 1018
    Pop $DesktopShortcutDialog

    ${NSD_CreateCheckbox} 0 0 100% 12u "デスクトップにショートカットを作成する / Create a desktop shortcut"
    Pop $DesktopShortcutCheckbox
    ${NSD_SetState} $DesktopShortcutCheckbox ${BST_CHECKED}
    StrCpy $DesktopShortcutState "1"

    nsDialogs::Show
FunctionEnd

Function DesktopShortcutPageLeave
    ${NSD_GetState} $DesktopShortcutCheckbox $DesktopShortcutState
FunctionEnd

; ---------------------------------------------------------------------------
; Install
; ---------------------------------------------------------------------------
Section "Install" SEC_INSTALL
    SetOutPath "$INSTDIR"

    File "${BINARY_PATH}"
    File "${LICENSE_PATH}"

    WriteRegStr HKCU "Software\${APP_NAME}" "InstallDir" "$INSTDIR"

    ; Start Menu shortcut
    CreateDirectory "$SMPROGRAMS\${APP_NAME}"
    CreateShortCut "$SMPROGRAMS\${APP_NAME}\${APP_NAME}.lnk" "$INSTDIR\stormforge-native.exe"
    CreateShortCut "$SMPROGRAMS\${APP_NAME}\Uninstall ${APP_NAME}.lnk" "$INSTDIR\Uninstall.exe"

    ; Optional desktop shortcut
    ${If} $DesktopShortcutState == "1"
        CreateShortCut "$DESKTOP\${APP_NAME}.lnk" "$INSTDIR\stormforge-native.exe"
    ${EndIf}

    ; Uninstaller
    WriteUninstaller "$INSTDIR\Uninstall.exe"

    ; "Programs and Features" registration
    WriteRegStr HKCU "${UNINSTALL_REG_KEY}" "DisplayName" "${APP_NAME}"
    WriteRegStr HKCU "${UNINSTALL_REG_KEY}" "DisplayVersion" "${VERSION}"
    WriteRegStr HKCU "${UNINSTALL_REG_KEY}" "DisplayIcon" "$INSTDIR\stormforge-native.exe"
    WriteRegStr HKCU "${UNINSTALL_REG_KEY}" "Publisher" "${COMPANY_NAME}"
    WriteRegStr HKCU "${UNINSTALL_REG_KEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
    WriteRegStr HKCU "${UNINSTALL_REG_KEY}" "InstallLocation" "$INSTDIR"
    WriteRegDWORD HKCU "${UNINSTALL_REG_KEY}" "NoModify" 1
    WriteRegDWORD HKCU "${UNINSTALL_REG_KEY}" "NoRepair" 1

    ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
    IntFmt $0 "0x%08X" $0
    WriteRegDWORD HKCU "${UNINSTALL_REG_KEY}" "EstimatedSize" "$0"
SectionEnd

; ---------------------------------------------------------------------------
; Uninstall
;
; NOTE: deliberately does NOT remove %APPDATA%\stormforge or
; %APPDATA%\StormForge - that data is shared with the Electron build of
; StormForge, so removing it here would break the other build too.
; ---------------------------------------------------------------------------
Section "Uninstall"
    Delete "$INSTDIR\stormforge-native.exe"
    Delete "$INSTDIR\LICENSE"
    Delete "$INSTDIR\Uninstall.exe"
    RMDir "$INSTDIR"

    Delete "$SMPROGRAMS\${APP_NAME}\${APP_NAME}.lnk"
    Delete "$SMPROGRAMS\${APP_NAME}\Uninstall ${APP_NAME}.lnk"
    RMDir "$SMPROGRAMS\${APP_NAME}"
    Delete "$DESKTOP\${APP_NAME}.lnk"

    DeleteRegKey HKCU "${UNINSTALL_REG_KEY}"
    DeleteRegKey HKCU "Software\${APP_NAME}"
SectionEnd
