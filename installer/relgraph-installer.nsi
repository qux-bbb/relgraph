; RelGraph Windows installer (NSIS 3).
; Build from the repository root with scripts\build-installer.ps1.

Unicode true
ManifestDPIAware true
SetCompressor /SOLID lzma
SetCompressorDictSize 32
ShowInstDetails show
ShowUninstDetails show
BrandingText "${APP_NAME} ${VERSION}"

!include "MUI2.nsh"
!include "LogicLib.nsh"
!include "x64.nsh"

!ifndef VERSION
  !define VERSION "0.1.0"
!endif
!ifndef SOURCE_EXE
  !define SOURCE_EXE "${__FILEDIR__}\..\target\release\relgraph.exe"
!endif
!ifndef ICON_FILE
  !define ICON_FILE "${__FILEDIR__}\..\crates\relgraph-app\assets\app-icon.ico"
!endif
!ifndef OUTFILE
  !define OUTFILE "${__FILEDIR__}\..\dist\RelGraph-${VERSION}-windows-x64-setup.exe"
!endif

!define APP_NAME "RelGraph"
!define EXE_NAME "relgraph.exe"
!define UNINSTALLER_NAME "uninstall.exe"
!define APP_REG_KEY "Software\RelGraph"
!define UNINSTALL_REG_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\RelGraph"
!define APP_PATHS_KEY "Software\Microsoft\Windows\CurrentVersion\App Paths\relgraph.exe"
!define PROJECT_URL "https://github.com/qux-bbb/relgraph"

Name "${APP_NAME} ${VERSION}"
Caption "${APP_NAME} ${VERSION} 安装"
OutFile "${OUTFILE}"
InstallDir "$LOCALAPPDATA\Programs\${APP_NAME}"
InstallDirRegKey HKCU "${APP_REG_KEY}" "InstallDir"
RequestExecutionLevel user
Icon "${ICON_FILE}"
UninstallIcon "${ICON_FILE}"

VIProductVersion "${VERSION}.0"
VIAddVersionKey /LANG=2052 "ProductName" "${APP_NAME}"
VIAddVersionKey /LANG=2052 "ProductVersion" "${VERSION}"
VIAddVersionKey /LANG=2052 "FileDescription" "${APP_NAME} ${VERSION} 安装程序"
VIAddVersionKey /LANG=2052 "FileVersion" "${VERSION}.0"
VIAddVersionKey /LANG=2052 "CompanyName" "${APP_NAME}"
VIAddVersionKey /LANG=2052 "Comments" "本地优先的人物与关系图谱"
VIAddVersionKey /LANG=2052 "LegalCopyright" "RelGraph contributors"

!define MUI_ABORTWARNING
!define MUI_ICON "${ICON_FILE}"
!define MUI_UNICON "${ICON_FILE}"
!define MUI_WELCOMEPAGE_TITLE "欢迎安装 ${APP_NAME} ${VERSION}"
!define MUI_WELCOMEPAGE_TEXT "这是一个本地优先的 Windows 人物与关系图谱应用。$\r$\n$\r$\n安装程序会在你的用户目录中安装 RelGraph，并创建开始菜单快捷方式；你也可以选择创建桌面快捷方式。$\r$\n$\r$\n你的资料库和设置保存在独立的用户数据位置，卸载 RelGraph 不会删除这些用户数据。"
!define MUI_DIRECTORYPAGE_TEXT_TOP "请选择 RelGraph 的安装位置。这是一个当前用户安装，不需要管理员权限。"
!define MUI_DIRECTORYPAGE_TEXT_DESTINATION "安装文件夹"
!define MUI_FINISHPAGE_RUN "$INSTDIR\${EXE_NAME}"
!define MUI_FINISHPAGE_RUN_TEXT "运行 ${APP_NAME}"
!define MUI_FINISHPAGE_LINK "访问项目主页（GitHub）"
!define MUI_FINISHPAGE_LINK_LOCATION "${PROJECT_URL}"

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "SimpChinese"

Function .onInit
  ${IfNot} ${RunningX64}
    MessageBox MB_ICONSTOP "${APP_NAME} 仅支持 64 位 Windows 10/11。" /SD IDOK
    SetErrorLevel 2
    Abort
  ${EndIf}
  SetShellVarContext current
  SetRegView 64
FunctionEnd

Section "RelGraph 程序（必需）" SecMain
  SectionIn RO
  SetOutPath "$INSTDIR"
  SetOverwrite on
  File "${SOURCE_EXE}"
  WriteUninstaller "$INSTDIR\${UNINSTALLER_NAME}"

  CreateDirectory "$SMPROGRAMS\RelGraph"
  CreateShortCut "$SMPROGRAMS\RelGraph\RelGraph.lnk" "$INSTDIR\relgraph.exe" "" "$INSTDIR\relgraph.exe" 0
  CreateShortCut "$SMPROGRAMS\RelGraph\卸载 RelGraph.lnk" "$INSTDIR\${UNINSTALLER_NAME}" "" "$INSTDIR\${UNINSTALLER_NAME}" 0

  WriteRegStr HKCU "${APP_REG_KEY}" "InstallDir" "$INSTDIR"
  WriteRegStr HKCU "${APP_REG_KEY}" "Version" "${VERSION}"
  WriteRegStr HKCU "${APP_PATHS_KEY}" "" "$INSTDIR\relgraph.exe"

  WriteRegStr HKCU "${UNINSTALL_REG_KEY}" "DisplayName" "RelGraph"
  WriteRegStr HKCU "${UNINSTALL_REG_KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINSTALL_REG_KEY}" "Publisher" "RelGraph"
  WriteRegStr HKCU "${UNINSTALL_REG_KEY}" "DisplayIcon" "$INSTDIR\relgraph.exe,0"
  WriteRegStr HKCU "${UNINSTALL_REG_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTALL_REG_KEY}" "URLInfoAbout" "${PROJECT_URL}"
  WriteRegStr HKCU "${UNINSTALL_REG_KEY}" "UninstallString" "$\"$INSTDIR\${UNINSTALLER_NAME}$\""
  WriteRegStr HKCU "${UNINSTALL_REG_KEY}" "QuietUninstallString" "$\"$INSTDIR\${UNINSTALLER_NAME}$\" /S"
  WriteRegDWORD HKCU "${UNINSTALL_REG_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTALL_REG_KEY}" "NoRepair" 1
SectionEnd

Section "桌面快捷方式" SecDesktop
  CreateShortCut "$DESKTOP\RelGraph.lnk" "$INSTDIR\relgraph.exe" "" "$INSTDIR\relgraph.exe" 0
SectionEnd

!insertmacro MUI_FUNCTION_DESCRIPTION_BEGIN
  !insertmacro MUI_DESCRIPTION_TEXT ${SecMain} "安装 RelGraph 主程序、开始菜单入口和卸载程序。"
  !insertmacro MUI_DESCRIPTION_TEXT ${SecDesktop} "在当前用户的桌面创建 RelGraph 快捷方式。"
!insertmacro MUI_FUNCTION_DESCRIPTION_END

Function un.onInit
  SetShellVarContext current
  SetRegView 64
FunctionEnd

Section "Uninstall"
  Delete "$DESKTOP\RelGraph.lnk"
  Delete "$SMPROGRAMS\RelGraph\RelGraph.lnk"
  Delete "$SMPROGRAMS\RelGraph\卸载 RelGraph.lnk"
  RMDir "$SMPROGRAMS\RelGraph"

  Delete "$INSTDIR\relgraph.exe"
  Delete "$INSTDIR\${UNINSTALLER_NAME}"
  RMDir "$INSTDIR"

  DeleteRegKey HKCU "${UNINSTALL_REG_KEY}"
  DeleteRegKey HKCU "${APP_PATHS_KEY}"
  DeleteRegKey HKCU "${APP_REG_KEY}"
SectionEnd
