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
Caption "${APP} Kurulumu"
OutFile "${OUT}"
InstallDir "$LOCALAPPDATA\Programs\${APP}"
InstallDirRegKey HKCU "Software\${APP}" "InstallDir"
RequestExecutionLevel user
BrandingText " "
; Yüksek DPI ekranda yazılar bulanık olmasın; teknik ayrıntı listesi yerine yalnız ilerleme.
ManifestDPIAware true
ShowInstDetails nevershow
ShowUninstDetails nevershow

VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "${APP}"
VIAddVersionKey "FileDescription" "${APP} kurulumu"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "LegalCopyright" "Kişisel kullanım"

!include "MUI2.nsh"
!include "FileFunc.nsh"

; ---- görünüm: uygulamanın koyu teması ve kendi görselleri ----
!define MUI_ICON "../assets/soundify.ico"
!define MUI_UNICON "../assets/soundify.ico"
!define MUI_ABORTWARNING
!define MUI_ABORTWARNING_TEXT "${APP} kurulumu yarıda kalacak. Çıkılsın mı?"
!define MUI_BGCOLOR "0B0B0C"
!define MUI_TEXTCOLOR "F2F2F4"
!define MUI_WELCOMEFINISHPAGE_BITMAP "kurulum-yan.bmp"
!define MUI_UNWELCOMEFINISHPAGE_BITMAP "kurulum-yan.bmp"
!define MUI_HEADERIMAGE
!define MUI_HEADERIMAGE_RIGHT
!define MUI_HEADERIMAGE_BITMAP "kurulum-ust.bmp"
!define MUI_HEADERIMAGE_UNBITMAP "kurulum-ust.bmp"
!define MUI_INSTFILESPAGE_COLORS "C8C8D0 121214"
!define MUI_INSTFILESPAGE_PROGRESSBAR "smooth"

; ---- sayfalar: Hoş geldin → Kuruluyor → Hazır (klasör sorulmaz; yönetici izni gerekmez) ----
!define MUI_WELCOMEPAGE_TITLE "${APP}'a hoş geldin"
!define MUI_WELCOMEPAGE_TEXT "Spotify ve SoundCloud tek pencerede, tek kuyrukta.$\r$\n$\r$\nKurulum birkaç saniye sürer ve yönetici izni istemez. İlk açılışta hesaplarını adım adım bağlarsın.$\r$\n$\r$\nBaşlamak için Kur'a tıkla."
!define MUI_WELCOMEPAGE_TITLE_3LINES
!define MUI_PAGE_CUSTOMFUNCTION_SHOW WelcomeShow
!insertmacro MUI_PAGE_WELCOME

!define MUI_PAGE_HEADER_TEXT "${APP} kuruluyor"
!define MUI_PAGE_HEADER_SUBTEXT "Dosyalar yerleştiriliyor, birazdan hazır."
!insertmacro MUI_PAGE_INSTFILES

!define MUI_FINISHPAGE_TITLE "${APP} hazır"
!define MUI_FINISHPAGE_TEXT "Kurulum bitti. ${APP} Başlat menüsünde.$\r$\n$\r$\nYeni sürümler çıktıkça uygulama kendini günceller."
!define MUI_FINISHPAGE_RUN "$INSTDIR\${APP}.exe"
!define MUI_FINISHPAGE_RUN_TEXT "${APP}'ı şimdi aç"
!define MUI_FINISHPAGE_SHOWREADME ""
!define MUI_FINISHPAGE_SHOWREADME_TEXT "Masaüstüne kısayol koy"
!define MUI_FINISHPAGE_SHOWREADME_FUNCTION DesktopShortcut
!define MUI_FINISHPAGE_LINK "Sürüm notları"
!define MUI_FINISHPAGE_LINK_LOCATION "https://github.com/sar0o/soundify-releases/releases"
!define MUI_FINISHPAGE_LINK_COLOR "1ED760"
!define MUI_FINISHPAGE_BUTTON "Bitir"
!define MUI_PAGE_CUSTOMFUNCTION_SHOW FinishShow
!insertmacro MUI_PAGE_FINISH

!define MUI_PAGE_HEADER_TEXT "${APP} kaldırılıyor"
!define MUI_PAGE_HEADER_SUBTEXT "Bu bilgisayardan kaldırılacak."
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
  ; Masaüstü kısayolu: elle kurulumda bitiş sayfasındaki seçenekle; güncellemede varsa yenilenir.
  IfFileExists "$DESKTOP\${APP}.lnk" 0 +2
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

; Hoş geldin sayfasında düğme doğrudan "Kur".
Function WelcomeShow
  GetDlgItem $0 $HWNDPARENT 1
  SendMessage $0 ${WM_SETTEXT} 0 "STR:Kur"
FunctionEnd

; Windows'un temalı onay kutuları yazıyı hep siyah çizer (koyu zeminde okunmuyordu): tema
; kapatılıp yazı açık renge alınır.
Function FinishShow
  System::Call 'uxtheme::SetWindowTheme(p $mui.FinishPage.Run, w " ", w " ")'
  SetCtlColors $mui.FinishPage.Run F2F2F4 0B0B0C
  System::Call 'uxtheme::SetWindowTheme(p $mui.FinishPage.ShowReadme, w " ", w " ")'
  SetCtlColors $mui.FinishPage.ShowReadme F2F2F4 0B0B0C
FunctionEnd

Function DesktopShortcut
  CreateShortcut "$DESKTOP\${APP}.lnk" "$INSTDIR\${APP}.exe" "" "$INSTDIR\${APP}.exe" 0
FunctionEnd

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
