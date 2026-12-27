Scriptname SFOAR_Actor extends Actor

; Attach once to a specific reference with its own set of exclusive route keys.
FormList Property Routes Auto Const Mandatory
Int Property Perspective = 3 Auto Const
Bool Property EnableCompare = False Auto Const
Guard RouteGuard ProtectsFunctionLogic
Keyword applied
Bool attached = False
Bool baselineOnly = False
Bool retryPending = False
Bool watchingPlayer = False

Event OnLoad()
    Refresh(1)
EndEvent

Event OnCellAttach()
    Refresh(1)
EndEvent

Event OnPlayerLoadGame()
    Refresh(1)
EndEvent

; A participating NPC cannot assume it receives a player-only event locally.
Event Actor.OnPlayerLoadGame(Actor akSender)
    If akSender == Game.GetPlayer()
        Refresh(3)
    EndIf
EndEvent

Event OnRaceSwitchComplete()
    Refresh(3)
EndEvent

Event OnCombatStateChanged(ObjectReference akTarget, Int aeCombatState)
    Refresh(0)
EndEvent

Event OnItemEquipped(Form akBaseObject, ObjectReference akReference)
    Refresh(0)
EndEvent

Event OnItemUnequipped(Form akBaseObject, ObjectReference akReference)
    Refresh(0)
EndEvent

Event OnSit(ObjectReference akFurniture)
    Refresh(0)
EndEvent

Event OnGetUp(ObjectReference akFurniture)
    Refresh(0)
EndEvent

Event OnTimer(Int aiTimerID)
    If aiTimerID == 761
        Refresh(2)
    EndIf
EndEvent

Event OnActivate(ObjectReference akActionRef)
    If EnableCompare && akActionRef == Game.GetPlayer()
        Compare()
    EndIf
EndEvent

Event OnCellDetach()
    Refresh(-1)
EndEvent

Event OnUnload()
    Refresh(-1)
EndEvent

Event OnDying(ObjectReference akKiller)
    Refresh(-1)
EndEvent

Event OnReset()
    Refresh(-1)
EndEvent

; Explicit event entry points for packs. There is no scheduled update loop.
Function Reevaluate()
    Refresh(0)
EndFunction

Function Compare()
    If EnableCompare
        Refresh(4, True)
    EndIf
EndFunction

Function ReadConfigs()
    If EnableCompare
        Int loaded = SFOAR_API.Reload()
        If loaded < 0
            Debug.Notification("OAR reload failed. Previous rules retained.")
        Else
            Debug.Notification("OAR configs loaded " + loaded)
            Refresh(4, False, True)
        EndIf
    EndIf
EndFunction

Int Function Decision()
    Form baseForm = GetBaseObject()
    Race actorRace = GetRace()
    If !baseForm || !actorRace
        Return 0
    EndIf
    Int flags = 0
    If IsInCombat()
        flags += 1
    EndIf
    If IsSneaking()
        flags += 2
    EndIf
    If IsWeaponDrawn()
        flags += 4
    EndIf
    If IsPlayerTeammate()
        flags += 8
    EndIf
    ActorBase actualBase = GetLeveledActorBase()
    If actualBase
        Int sex = actualBase.GetSex()
        If sex == 0
            flags += 128
        ElseIf sex == 1
            flags += 192
        EndIf
    EndIf
    Weapon equipped = GetEquippedWeapon()
    Int weaponID = 0
    If equipped
        weaponID = equipped.GetFormID()
    EndIf
    Return SFOAR_API.SelectRoute(GetFormID(), baseForm.GetFormID(), actorRace.GetFormID(), Routes.GetFormID(), Perspective, weaponID, flags, GetLevel(), -1)
EndFunction

; Only consider an exact FLST member. Refuse to layer a key over a different
; owner's active route. The native evaluator never directly mutates a form.
Keyword Function FindRoute(Int formID)
    If formID == 0
        Return None
    EndIf
    Int size = Routes.GetSize()
    If size > 64
        Return None
    EndIf
    Int i = 0
    Keyword selected = None
    While i < size
        Keyword entry = Routes.GetAt(i) as Keyword
        If !entry || (entry != applied && HasKeyword(entry))
            Return None
        EndIf
        If entry.GetFormID() == formID
            selected = entry
        EndIf
        i += 1
    EndWhile
    Return selected
EndFunction

; Negative releases ownership. 0 is an ordinary event. 1 attaches.
; 2 is the single pending retry. 3 rechecks a previously attached graph.
; 4 comes from a live direct action and can recover a missed attach.
Function Refresh(Int lifecycle, Bool toggle = False, Bool reassert = False)
    LockGuard RouteGuard
        If lifecycle == 1 || (lifecycle == 4 && Is3DLoaded() && !IsDead())
            attached = True
            Actor playerRef = Game.GetPlayer()
            If !watchingPlayer && playerRef && playerRef != Self
                watchingPlayer = RegisterForRemoteEvent(playerRef, "OnPlayerLoadGame")
            EndIf
        EndIf
        If lifecycle == 1 || (lifecycle == 3 && attached)
            retryPending = True
            StartTimer(0.60, 761)
        ElseIf lifecycle < 0
            attached = False
            If watchingPlayer
                UnregisterForRemoteEvent(Game.GetPlayer(), "OnPlayerLoadGame")
                watchingPlayer = False
            EndIf
            If retryPending
                retryPending = False
                CancelTimer(761)
            EndIf
        EndIf
        If (lifecycle != 2 || retryPending) && (lifecycle != 3 || attached)
            If lifecycle == 2
                retryPending = False
            EndIf
            Bool live = attached && Is3DLoaded() && !IsDead()
            ; A suspended native session reports -1. Never interpret this
            ; temporary absence as a request to erase a saved choice.
            If !live || SFOAR_API.RuleCount() >= 0
                If live && toggle && EnableCompare
                    baselineOnly = !baselineOnly
                EndIf
                If applied && (!Routes || !Routes.HasForm(applied) || !HasKeyword(applied))
                    applied = None
                EndIf
                Keyword wanted = None
                If live && !baselineOnly && Routes
                    wanted = FindRoute(Decision())
                EndIf
                Bool changed = False
                If applied && wanted != applied
                    ResetKeyword(applied)
                    If !HasKeyword(applied)
                        applied = None
                        changed = True
                    Else
                        Debug.Trace("SFOAR could not release its route on " + Self)
                    EndIf
                EndIf
                If !applied && wanted && !HasKeyword(wanted)
                    AddKeyword(wanted)
                    If HasKeyword(wanted)
                        applied = wanted
                        changed = True
                    Else
                        Debug.Trace("SFOAR could not apply the route on " + Self)
                    EndIf
                EndIf
                If live && (changed || ((lifecycle == 2 || reassert) && applied))
                    AttemptAnimationSetSwitch()
                    Debug.Trace("SFOAR requested a set switch on " + Self + " key " + applied)
                EndIf
                If live && toggle && EnableCompare
                    If applied != wanted
                        Debug.Notification("OAR keyword change failed.")
                    ElseIf baselineOnly
                        Debug.Notification("OAR off. Original idle requested.")
                    ElseIf applied
                        Debug.Notification("OAR on. Talking idle requested.")
                    ElseIf SFOAR_API.RuleCount() < 1
                        Debug.Notification("OAR has no rules. Check SFSE and SFOAR.log.")
                    Else
                        Debug.Notification("OAR on. Keeping original idle.")
                    EndIf
                EndIf
            EndIf
        EndIf
    EndLockGuard
EndFunction
