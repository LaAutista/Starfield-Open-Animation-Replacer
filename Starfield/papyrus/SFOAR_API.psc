Scriptname SFOAR_API Native Hidden

; Returns a packed keyword FormID or zero for the authored baseline.
Int Function SelectRoute(Int aiActor, Int aiBase, Int aiRace, Int aiGroup, Int aiView, Int aiWeapon, Int aiFlags, Int aiLevel, Int aiMagazine) Global Native

; Number of accepted configs, or -1 if the previous set was retained.
Int Function Reload() Global Native
Int Function RuleCount() Global Native
