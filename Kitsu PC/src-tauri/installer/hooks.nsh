; After every install or update, tell Windows the icons changed so the taskbar,
; Start menu and pinned shortcuts drop the cached old Kitsu icon.
!macro NSIS_HOOK_POSTINSTALL
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
!macroend
