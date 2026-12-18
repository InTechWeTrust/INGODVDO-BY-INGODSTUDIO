; INGODVDO installer pages.
;
; Install: which models the app downloads on its first start (first-run.json beside the program,
; read once by the Models page). The runtimes come every time, updates included: after copying the
; program the installer runs ingodvdo.exe --setup-runtime, which downloads Tela, Basalt and Bandit v2
; (each pinned by SHA-256) when they are missing, so this installer stays small. An update that moves
; to a newer Tela downloads only that, and the older Tela folder goes to the Recycle Bin.
;
; Uninstall: what goes with the program. The app itself removes the items
; (ingodvdo.exe --uninstall app|models|media|all, src/uninstall.rs): only what it lists as its own,
; and always to the Windows Recycle Bin.
!include nsDialogs.nsh
; Version of the Visual C++ Redistributable carried below (tools/vcredist.ps1 writes it).
!include "${__FILEDIR__}\vcredist\vcredist.nsh"

Var IngodChoice
Var IngodNone
Var IngodStandard
Var IngodEvery

Page custom IngodModelsShow IngodModelsLeave

Function IngodModelsShow
  ; A silent or update run downloads nothing new.
  StrCpy $IngodChoice "none"
  IfSilent 0 +2
    Abort
  ClearErrors
  ${GetOptions} $CMDLINE "/UPDATE" $0
  ${IfNot} ${Errors}
    Abort
  ${EndIf}
  StrCpy $IngodChoice "standard"
  !insertmacro MUI_HEADER_TEXT "โมเดล · Models" "แอปดาวน์โหลดให้ตอนเปิดครั้งแรก ทีละตัว หยุดและต่อได้ · The app downloads them on first start, one by one; stop and resume any time"
  nsDialogs::Create 1018
  Pop $0
  ${NSD_CreateRadioButton} 0 2u 100% 24u "1. โมเดลมาตรฐาน (แนะนำ) · ประมาณ 139 GB · 19 รายการ$\r$\n    Standard models (recommended) · about 139 GB · 19 items"
  Pop $IngodStandard
  ${NSD_CreateRadioButton} 0 30u 100% 24u "2. ไม่โหลดโมเดล (มีโมเดลอยู่แล้ว เลือกโฟลเดอร์ Models ในแอปทีหลัง)$\r$\n    No models (you already have them; point the app at your Models folder later)"
  Pop $IngodNone
  ${NSD_CreateRadioButton} 0 58u 100% 24u "3. ครบทุกโมเดล (ทุกขนาด INT8 / INT4 / NVFP4, Drama-3 Max, สมอง GODO ในเครื่อง) · ประมาณ 295 GB · 31 รายการ$\r$\n    Every model (all sizes, Drama-3 Max, GODO's local brain) · about 295 GB · 31 items"
  Pop $IngodEvery
  ${NSD_Check} $IngodStandard
  ${NSD_CreateLabel} 0 90u 100% 46u "ทุกตัวเลือก: ตัวติดตั้งโหลด runtime ราว 0.8 GB (Tela, Basalt, Bandit v2) ข้อ 1 และ 3 แอปโหลด Drama-3 runtime 0.8 GB ให้ตอนเปิดครั้งแรกด้วย ไลเซนส์ของแต่ละโมเดลดูได้ในหน้าโมเดล$\r$\nEvery choice: the installer fetches about 0.8 GB of runtimes, with 1 and 3 the app also gets the 0.8 GB Drama-3 runtime on first start. Model licenses are on the Models page."
  Pop $0
  nsDialogs::Show
FunctionEnd

Function IngodModelsLeave
  ${NSD_GetState} $IngodNone $0
  ${If} $0 = ${BST_CHECKED}
    StrCpy $IngodChoice "none"
  ${EndIf}
  ${NSD_GetState} $IngodEvery $0
  ${If} $0 = ${BST_CHECKED}
    StrCpy $IngodChoice "all"
  ${EndIf}
FunctionEnd

; Sets $0 to 1 when the installed Visual C++ Redistributable is at least the one carried here.
Function IngodVcRedistCurrent
  StrCpy $0 0
  SetRegView 64
  ClearErrors
  ReadRegDWORD $1 HKLM "SOFTWARE\Microsoft\VisualStudio\14.0\VC\Runtimes\x64" "Installed"
  ReadRegDWORD $2 HKLM "SOFTWARE\Microsoft\VisualStudio\14.0\VC\Runtimes\x64" "Minor"
  ReadRegDWORD $3 HKLM "SOFTWARE\Microsoft\VisualStudio\14.0\VC\Runtimes\x64" "Bld"
  SetRegView lastused
  ${If} ${Errors}
    Return
  ${EndIf}
  ${If} $1 = 1
    ${If} $2 > ${VCREDIST_MINOR}
      StrCpy $0 1
    ${ElseIf} $2 = ${VCREDIST_MINOR}
    ${AndIf} $3 >= ${VCREDIST_BLD}
      StrCpy $0 1
    ${EndIf}
  ${EndIf}
FunctionEnd

Function IngodVcRedist
  Call IngodVcRedistCurrent
  ${If} $0 = 1
    Return
  ${EndIf}
  DetailPrint "INGODVDO: ติดตั้ง Microsoft Visual C++ Redistributable · installing the Microsoft Visual C++ Redistributable"
  InitPluginsDir
  File "/oname=$PLUGINSDIR\vc_redist.x64.exe" "${__FILEDIR__}\vcredist\vc_redist.x64.exe"
  ; ShellExecute, not CreateProcess: the redistributable asks Windows for administrator rights.
  ExecShellWait "open" "$PLUGINSDIR\vc_redist.x64.exe" "/install /quiet /norestart" SW_HIDE
  Delete "$PLUGINSDIR\vc_redist.x64.exe"
  Call IngodVcRedistCurrent
  ${If} $0 <> 1
    DetailPrint "INGODVDO: ติดตั้ง Visual C++ ไม่สำเร็จ ติดตั้งเองได้จาก https://aka.ms/vc14/vc_redist.x64.exe แล้วติดตั้ง INGODVDO อีกครั้ง · The Visual C++ Redistributable did not install; get it from https://aka.ms/vc14/vc_redist.x64.exe and run this installer again."
    MessageBox MB_ICONEXCLAMATION|MB_OK "ยังไม่มี Microsoft Visual C++ Redistributable ในเครื่องนี้ INGODVDO จะเปิดไม่ได้$\r$\nติดตั้งจาก https://aka.ms/vc14/vc_redist.x64.exe แล้วรันตัวติดตั้งนี้อีกครั้ง$\r$\n$\r$\nThe Microsoft Visual C++ Redistributable is missing, so INGODVDO cannot start.$\r$\nInstall it from https://aka.ms/vc14/vc_redist.x64.exe, then run this installer again." /SD IDOK
  ${EndIf}
FunctionEnd

!macro NSIS_HOOK_POSTINSTALL
  ${If} $UpdateMode <> 1
    ${If} $IngodChoice == ""
      StrCpy $IngodChoice "none"
    ${EndIf}
    FileOpen $0 "$INSTDIR\first-run.json" w
    FileWrite $0 '{"models":"$IngodChoice"}'
    FileClose $0
  ${EndIf}
  ; Visual C++ Redistributable (x64): ingodvdo.exe, tela.exe and basalt.exe need MSVCP140.dll and
  ; VCRUNTIME140.dll. Microsoft's own installer runs only when this PC has none or an older one; it
  ; asks for administrator rights once. Without it nothing below can start.
  Call IngodVcRedist
  ; Runtimes: Tela, Basalt and Bandit v2 (no Python), on install and on update; a step already in
  ; place is skipped. Its lines show in the details box; a failed step can run again from Settings
  ; in the app, and until then the app keeps the Tela it has.
  SetDetailsView show
  DetailPrint "INGODVDO: ดาวน์โหลด runtime ที่ยังไม่มี · downloading the runtimes that are missing (up to 0.8 GB)"
  nsExec::ExecToLog '"$INSTDIR\${MAINBINARYNAME}.exe" --setup-runtime'
  Pop $0
  ${If} $0 <> 0
    DetailPrint "INGODVDO: บางขั้นยังไม่เสร็จ เปิดแอปแล้วกด ตั้งค่า → ติดตั้ง runtime ให้อัตโนมัติ · Some steps did not finish; run them again from Settings in the app."
  ${EndIf}
!macroend

Var IngodScope
Var IngodModels
Var IngodMedia

UninstPage custom un.IngodScopeShow un.IngodScopeLeave

Function un.IngodScopeShow
  StrCpy $IngodScope "app"
  IfSilent 0 +2
    Abort
  ; An update (/UPDATE) or a passive run (/P) removes the program files only.
  ClearErrors
  ${GetOptions} $CMDLINE "/UPDATE" $0
  ${IfNot} ${Errors}
    Abort
  ${EndIf}
  ClearErrors
  ${GetOptions} $CMDLINE "/P" $0
  ${IfNot} ${Errors}
    Abort
  ${EndIf}
  !insertmacro MUI_HEADER_TEXT "ลบอะไรบ้าง · What to remove" "โปรแกรมถูกถอนเสมอ ติ๊กเพิ่มถ้าจะลบโมเดลหรือมีเดียด้วย · The program always goes; tick to remove models or media too"
  nsDialogs::Create 1018
  Pop $0
  ${NSD_CreateLabel} 0 0 100% 20u "โปรแกรมและ runtime (Tela, Basalt, Python เสียง) ถูกถอนเสมอ$\r$\nThe program and its runtimes (Tela, Basalt, speech Python) always go."
  Pop $0
  ${NSD_CreateCheckbox} 0 26u 100% 24u "ลบโมเดลที่แอปติดตั้งด้วย (ไม่ติ๊ก = เก็บโมเดลไว้ใช้ต่อ)$\r$\nAlso remove the models the app installed (unticked = keep them)"
  Pop $IngodModels
  ${NSD_CreateCheckbox} 0 54u 100% 24u "ลบมีเดียด้วย: โปรเจ้ค คลิป เสียง ฐานข้อมูลและการตั้งค่า$\r$\nAlso remove media: projects, clips, sounds, the database and settings"
  Pop $IngodMedia
  ${NSD_CreateLabel} 0 86u 100% 40u "ทุกอย่างที่ลบจะไปอยู่ในถังรีไซเคิลของ Windows ลบเฉพาะไฟล์ที่แอปติดตั้งหรือสร้างเอง ไฟล์ของโปรแกรมอื่นในโฟลเดอร์ Models เดียวกันไม่ถูกแตะ$\r$\nEverything removed goes to the Windows Recycle Bin. Only files the app installed or made are taken; other programs' files in a shared Models folder stay."
  Pop $0
  nsDialogs::Show
FunctionEnd

Function un.IngodScopeLeave
  ${NSD_GetState} $IngodModels $0
  ${NSD_GetState} $IngodMedia $1
  ${If} $0 = ${BST_CHECKED}
  ${AndIf} $1 = ${BST_CHECKED}
    StrCpy $IngodScope "all"
  ${ElseIf} $0 = ${BST_CHECKED}
    StrCpy $IngodScope "models"
  ${ElseIf} $1 = ${BST_CHECKED}
    StrCpy $IngodScope "media"
  ${Else}
    StrCpy $IngodScope "app"
  ${EndIf}
FunctionEnd

!macro NSIS_HOOK_PREUNINSTALL
  ${If} $UpdateMode <> 1
    ${If} $IngodScope == ""
      StrCpy $IngodScope "app"
    ${EndIf}
    DetailPrint "INGODVDO: $IngodScope"
    nsExec::ExecToLog '"$INSTDIR\${MAINBINARYNAME}.exe" --uninstall $IngodScope'
    Pop $0
    ; The app data folder (database, settings) goes only with media, whatever the box below said.
    ${If} $IngodScope == "all"
    ${OrIf} $IngodScope == "media"
      StrCpy $DeleteAppDataCheckboxState 1
    ${Else}
      StrCpy $DeleteAppDataCheckboxState 0
    ${EndIf}
  ${EndIf}
!macroend
