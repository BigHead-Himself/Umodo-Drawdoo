#NoEnv
#NoTrayIcon
#SingleInstance Off
#InstallKeybdHook
SetBatchLines, -1
out := A_Args[1]
FileAppend, ready`n, %out%
return

; vk98: a key no keyboard has
$vk98::FileAppend, fired`n, %out%
