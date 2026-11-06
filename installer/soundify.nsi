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
!include "FileFunc.nsh"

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

; Uygulama içinden güncelleme: `Soundify-Kurulum.exe /S /BEKLE=<pid> /AC`
;   /BEKLE=<pid>  güncellemeyi başlatan Soundify sürecinin kapanmasını bekle (en çok 20 sn,
;                 sonra zorla kapat)
;   /AC           kurulum bitince Soundify'ı aç
; Sonuç kurulum programının klasöründeki kurulum.log'a yazılır; uygulama sonraki açılışta
; kurulum olmadıysa bunu gösterir.
Var WaitPid
Var Relaunch
Var Log

Function .onInit
  ${GetParameters} $R0
  ClearErrors
  ${GetOptions} $R0 "/BEKLE=" $WaitPid
  IfErrors 0 +2
    StrCpy $WaitPid ""
  ClearErrors
  ${GetOptions} $R0 "/AC" $R1
  IfErrors +2 0
    StrCpy $Relaunch "1"
FunctionEnd

!macro Log text
  FileWrite $Log "${text}$\r$\n"
!macroend

Section "Soundify" SecMain
  SectionIn RO
  ; Günlük yalnız uygulama içinden güncellemede (elle kurulumda İndirilenler'e dosya bırakmasın).
  StrCmp $WaitPid "" +2
    FileOpen $Log "$EXEDIR\kurulum.log" w
  !insertmacro Log "Soundify ${VERSION} kurulumu: $INSTDIR"

  ; Güncellemeyi başlatan uygulama kendiliğinden kapanıyor: bitmesini bekle.
  StrCmp $WaitPid "" closeothers
    System::Call 'kernel32::OpenProcess(i 0x00100000, i 0, i $WaitPid) p .r0'
    IntPtrCmp $0 0 closeothers
    System::Call 'kernel32::WaitForSingleObject(p r0, i 20000) i .r1'
    System::Call 'kernel32::CloseHandle(p r0)'
    IntCmp $1 0 closeothers
    !insertmacro Log "uygulama 20 sn'de kapanmadı, zorla kapatılıyor"
    nsExec::Exec 'taskkill /F /PID $WaitPid'
    Sleep 1000
  closeothers:
  ; Elle açılmış başka bir Soundify varsa kapanmasını iste.
  nsExec::Exec 'taskkill /IM ${APP}.exe'
  Sleep 800

  SetOutPath "$INSTDIR"
  ; Çalışan exe silinemez ama yeniden adlandırılabilir: hâlâ açık bir kopya olsa da yeni exe
  ; yazılır, kilit yüzünden sessizce eski sürümde kalınmaz.
  Delete "$INSTDIR\${APP}.eski.exe"
  IfFileExists "$INSTDIR\${APP}.exe" 0 write
    ClearErrors
    Rename "$INSTDIR\${APP}.exe" "$INSTDIR\${APP}.eski.exe"
    IfErrors 0 write
    !insertmacro Log "eski exe kenara alınamadı"
  write:
  SetOverwrite try
  File "/oname=${APP}.exe" "${EXE}"
  SetOverwrite on
  IfFileExists "$INSTDIR\${APP}.exe" written
    ; Yazılamadı: eski sürümü geri koy ki uygulama hiç açılmaz hale gelmesin.
    Rename "$INSTDIR\${APP}.eski.exe" "$INSTDIR\${APP}.exe"
    !insertmacro Log "yeni exe yazılamadı, eski sürüm geri kondu"
    FileClose $Log
    SetErrorLevel 2
    StrCmp $Relaunch "1" 0 +2
      Exec '"$INSTDIR\${APP}.exe"'
    Quit
  written:
  ; Kenara alınan eski exe kapandıysa silinir; açıksa bir sonraki kurulumda.
  Delete "$INSTDIR\${APP}.eski.exe"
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
  !insertmacro Log "kuruldu"
  FileClose $Log
SectionEnd

Function .onInstSuccess
  StrCmp $Relaunch "1" 0 +2
    Exec '"$INSTDIR\${APP}.exe"'
FunctionEnd

Section "Uninstall"
  nsExec::Exec 'taskkill /IM ${APP}.exe'
  Sleep 800
  Delete "$INSTDIR\${APP}.exe"
  Delete "$INSTDIR\${APP}.eski.exe"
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
