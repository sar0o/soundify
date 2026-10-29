; Soundify Windows kurulumu (NSIS). Yönetici izni istemez: kullanıcının kendi klasörüne
; (%LOCALAPPDATA%\Programs\Soundify) kurar, Başlat menüsü ve masaüstü kısayolu ekler,
; "Uygulamalar ve özellikler"de görünür ve oradan kaldırılır.
;
; Derleme: scripts/package-windows.sh (Mac'te makensis) ya da CI'da Windows'ta:
;   makensis /DVERSION=0.1.0 /DEXE=../target/x86_64-pc-windows-gnu/release/Soundify.exe installer\soundify.nsi

Unicode true
SetCompressor /SOLID lzma

!ifndef VERSION
  !define VERSION "0.1.0"
!endif
!ifndef EXE
  !define EXE "../target/x86_64-pc-windows-gnu/release/Soundify.exe"
!endif
!ifndef OUT
  !define OUT "../dist/Soundify-Kurulum-${VERSION}.exe"
!endif

!define APP "Soundify"
!define UNINST_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APP}"

Name "${APP}"
OutFile "${OUT}"
InstallDir "$LOCALAPPDATA\Programs\${APP}"
InstallDirRegKey HKCU "Software\${APP}" "InstallDir"
RequestExecutionLevel user
BrandingText "${APP} ${VERSION}"

VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "${APP}"
VIAddVersionKey "FileDescription" "${APP} kurulumu"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "LegalCopyright" "Kişisel kullanım"

!include "MUI2.nsh"

!define MUI_ICON "../assets/soundify.ico"
!define MUI_UNICON "../assets/soundify.ico"
!define MUI_ABORTWARNING

!define MUI_WELCOMEPAGE_TITLE "${APP} kurulumuna hoş geldin"
!define MUI_WELCOMEPAGE_TEXT "Spotify ve SoundCloud'u tek pencerede, tek kuyrukta dinlemek için ${APP} bu bilgisayara kurulacak.$\r$\n$\r$\nYönetici izni gerekmez. İlk açılışta hesaplarını adım adım bağlayacağın bir kurulum ekranı gelir.$\r$\n$\r$\nDevam etmek için İleri'ye tıkla."
!define MUI_FINISHPAGE_RUN "$INSTDIR\${APP}.exe"
!define MUI_FINISHPAGE_RUN_TEXT "${APP}'ı şimdi aç"

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "Turkish"

Section "Soundify" SecMain
  SectionIn RO
  ; Açık bir Soundify varsa kapat (dosya üzerine yazılabilsin; güncelleme kurulumunda).
  nsExec::Exec 'taskkill /IM ${APP}.exe'
  Sleep 800
  SetOutPath "$INSTDIR"
  File "/oname=${APP}.exe" "${EXE}"
  WriteUninstaller "$INSTDIR\Kaldir.exe"

  CreateShortcut "$SMPROGRAMS\${APP}.lnk" "$INSTDIR\${APP}.exe" "" "$INSTDIR\${APP}.exe" 0
  CreateShortcut "$DESKTOP\${APP}.lnk" "$INSTDIR\${APP}.exe" "" "$INSTDIR\${APP}.exe" 0

  WriteRegStr HKCU "Software\${APP}" "InstallDir" "$INSTDIR"
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayName" "${APP}"
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINST_KEY}" "Publisher" "Soundify"
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayIcon" "$INSTDIR\${APP}.exe"
  WriteRegStr HKCU "${UNINST_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINST_KEY}" "UninstallString" '"$INSTDIR\Kaldir.exe"'
  WriteRegDWORD HKCU "${UNINST_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINST_KEY}" "NoRepair" 1
  ; Tahmini boyut (KB): "Uygulamalar ve özellikler" listesinde görünür.
  WriteRegDWORD HKCU "${UNINST_KEY}" "EstimatedSize" 45000
SectionEnd

Section "Uninstall"
  nsExec::Exec 'taskkill /IM ${APP}.exe'
  Sleep 800
  Delete "$INSTDIR\${APP}.exe"
  Delete "$INSTDIR\Kaldir.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\${APP}.lnk"
  Delete "$DESKTOP\${APP}.lnk"
  DeleteRegKey HKCU "${UNINST_KEY}"
  DeleteRegKey HKCU "Software\${APP}"
  ; Kullanıcı verisi (hesap girişleri, geçmiş, Soundify playlist'leri) ancak istenirse silinir.
  MessageBox MB_YESNO|MB_ICONQUESTION "Hesap girişlerin, dinleme geçmişin ve Soundify playlist'lerin de silinsin mi?$\r$\n$\r$\nHayır dersen yeniden kurduğunda kaldığın yerden devam edersin." /SD IDNO IDNO keep
    RMDir /r "$APPDATA\soundify"
    RMDir /r "$LOCALAPPDATA\soundify"
  keep:
SectionEnd
