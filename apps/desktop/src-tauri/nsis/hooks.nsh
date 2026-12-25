; What Orc Notes adds to Tauri's Windows installer and uninstaller
; (windows-updater FR-004, ADR 0032).
;
; The installer puts its folder on the person's own PATH, and the uninstaller
; takes it out. The app does both (src/user_path.rs), because NSIS cuts a long
; PATH short: nothing here may read or write PATH. A PATH that can't be edited
; stays as it was, and never stops an install. When the app updates itself,
; PATH stays as the person has it.
;
; Windows won't overwrite or delete a program while it runs, and an agent can
; have orcnotes.exe running at any moment. It does let a running program be
; renamed. So, before anything is written or deleted, both programs move aside
; under a new name, and a running orcnotes.exe carries on from there. If either
; can't be moved, whatever did move goes back and nothing else happens, so the
; app and the CLI never end up at two versions. No orcnotes process is ended.
;
; A moved file is deleted at the end, or, while something still runs from it,
; by the next install or uninstall.

; Where each program went: empty when there was none to move, or it can't be.
Var MovedCli
Var MovedApp
Var MoveTries
; The program that can't be moved, or empty.
Var HeldFile

; What the app's step on PATH ended with: 0 when PATH changed, 1 when there was
; nothing to change, and anything else when it couldn't be changed.
Var PathResult

; How many times a move is tried, half a second apart: 30 seconds.
!define MOVE_TRIES 60

; Deletes the files earlier moves left. One still in use stays, without an
; error.
!macro ORCNOTES_DELETE_MOVED
  Delete "$INSTDIR\orcnotes.exe.old*"
  Delete "$INSTDIR\${MAINBINARYNAME}.exe.old*"
!macroend

; Moves `file` aside in its own folder and puts its new path in `moved`, or
; puts `file` in $HeldFile when it stays held.
!macro ORCNOTES_MOVE file moved
  StrCpy ${moved} ""
  ${If} $HeldFile == ""
  ${AndIf} ${FileExists} "$INSTDIR\${file}"
    ; A name no earlier move still uses.
    StrCpy $MoveTries 0
    ${Do}
      IntOp $MoveTries $MoveTries + 1
      StrCpy ${moved} "$INSTDIR\${file}.old$MoveTries"
    ${LoopWhile} ${FileExists} "${moved}"

    StrCpy $MoveTries 0
    ${Do}
      ClearErrors
      Rename "$INSTDIR\${file}" "${moved}"
      ${IfNot} ${Errors}
        ${ExitDo}
      ${EndIf}
      IntOp $MoveTries $MoveTries + 1
      ${If} $MoveTries >= ${MOVE_TRIES}
        StrCpy ${moved} ""
        StrCpy $HeldFile "${file}"
        ${ExitDo}
      ${EndIf}
      ${If} $MoveTries = 1
        DetailPrint "Another program has ${file} open. Waiting for it..."
      ${EndIf}
      Sleep 500
    ${Loop}
  ${EndIf}
!macroend

; Puts a moved program back.
!macro ORCNOTES_PUT_BACK file moved
  ${If} ${moved} != ""
    Rename "${moved}" "$INSTDIR\${file}"
  ${EndIf}
!macroend

; Moves both programs aside, or changes nothing, says why, and ends. `action`
; is what this run was to do: "installed" or "uninstalled".
!macro ORCNOTES_MOVE_ASIDE action
  ; Tauri's own check, which closes the app or asks to, comes first, so that a
  ; person who cancels there has changed nothing. Tauri runs it again after
  ; this and finds no app.
  !insertmacro CheckIfAppIsRunning "$INSTDIR\${MAINBINARYNAME}.exe" "${PRODUCTNAME}"

  !insertmacro ORCNOTES_DELETE_MOVED
  StrCpy $HeldFile ""
  !insertmacro ORCNOTES_MOVE "orcnotes.exe" $MovedCli
  !insertmacro ORCNOTES_MOVE "${MAINBINARYNAME}.exe" $MovedApp
  ${If} $HeldFile != ""
    !insertmacro ORCNOTES_PUT_BACK "orcnotes.exe" $MovedCli
    !insertmacro ORCNOTES_PUT_BACK "${MAINBINARYNAME}.exe" $MovedApp
    StrCpy $HeldFile "${PRODUCTNAME} wasn't ${action}, because another program has $HeldFile open. Nothing was changed, and the ${PRODUCTNAME} you have still works.$\n$\nClose the programs that use ${PRODUCTNAME}, such as your agents' terminals, then try again."
    ${If} ${Silent}
      !insertmacro WriteErrorToConsole "$HeldFile$\n"
    ${EndIf}
    MessageBox MB_OK|MB_ICONEXCLAMATION "$HeldFile" /SD IDOK
    SetErrorLevel 2
    Quit
  ${EndIf}
  ClearErrors
!macroend

; Runs `program`, the app, for the step on PATH that `flag` names. When it
; changed PATH, tells the programs that are running, so that a terminal
; opened next has it.
!macro ORCNOTES_PATH program flag
  ClearErrors
  ExecWait '"${program}" ${flag}' $PathResult
  ${If} ${Errors}
    StrCpy $PathResult 2
  ${EndIf}
  ${If} $PathResult = 0
    SendMessage ${HWND_BROADCAST} ${WM_SETTINGCHANGE} 0 "STR:Environment" /TIMEOUT=5000
  ${ElseIf} $PathResult <> 1
    DetailPrint "PATH couldn't be changed, so it stays as it was."
  ${EndIf}
  ClearErrors
!macroend

!macro NSIS_HOOK_PREINSTALL
  !insertmacro ORCNOTES_MOVE_ASIDE "installed"
!macroend

!macro NSIS_HOOK_POSTINSTALL
  ${If} $UpdateMode <> 1
    !insertmacro ORCNOTES_PATH "$INSTDIR\${MAINBINARYNAME}.exe" "--add-to-path"
  ${EndIf}
  !insertmacro ORCNOTES_DELETE_MOVED
!macroend

; An upgrade by hand runs the installed version's uninstaller first, unless
; the person chooses otherwise, so it holds to the same rule.
!macro NSIS_HOOK_PREUNINSTALL
  !insertmacro ORCNOTES_MOVE_ASIDE "uninstalled"
  ${If} $UpdateMode <> 1
  ${AndIf} $MovedApp != ""
    !insertmacro ORCNOTES_PATH "$MovedApp" "--remove-from-path"
  ${EndIf}
  !insertmacro ORCNOTES_DELETE_MOVED
!macroend
