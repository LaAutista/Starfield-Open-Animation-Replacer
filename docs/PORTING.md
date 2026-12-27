# Bringing an animation pack to Starfield

[Project home](../README.md) · [Pack contract](AUTHORING.md) · [Working with the source](BUILD.md)

SFOAR carries forward conditional animation selection. The unit of selection in Starfield is a **registered animation set on a specific actor**. Plan which references participate and which states they need before converting motions.

| Existing pack concept | Starfield implementation |
| --- | --- |
| Priority and conditions | Keep the intent of the rule. Translate supported predicates using the [condition table](AUTHORING.md#rule-format). Higher numbers win. |
| Individual clip substitution | Register an alternate subgraph row on the race with the same role, perspective and skeleton. Point it at the alternate animation folder followed by the original folder for fallback. |
| Target actor | Attach the actor adapter to a persistent reference. Supply its own list of exclusive keywords. A rule can narrow the match to an actor, base or race. |
| Motion files | Author Starfield AF/AFX pairs and matching graph registrations. Rebuild the files, offsets, idle and stance data for the intended graph. |
| Returning to vanilla | Give a higher-priority rule a null keyword or let every rule miss. Keep the baseline set registered. |
| Rule edits | Reload the configs and refresh the participating actor. Invalid edits leave the last valid table in place. Restart for changes to the master, scripts or assets. |

## What needs a new implementation

* Fallout 4's F4SE plugin, HKX files and native APIs target a different engine runtime. Install the Starfield DLL through SFSE.
* Clip hooks, annotation overrides, the in-game editor and third-party OAR plugin interfaces are outside this implementation.
* The adapter reads actor state on events. The perspective is declared by the pack. Aiming and magazine conditions require a provider that can report those values. An unknown value stays unknown even when negated.
* Blending, timing and playback are managed by Starfield. Test both directions of each transition in the intended graph.

## Test a pack

1. In a separate profile, place two persistent references with the same actor base. Attach the adapter to just one of them.
2. Observe a complete idle cycle with the rule enabled. Force the baseline and watch both actors, then return to the alternate. Check for a pose jump, frozen limbs or a changed control actor.
3. Trigger each higher-priority condition and let it clear. Repeat after the cell reloads.
4. Save in each state. Exit, relaunch through SFSE and load both saves. Confirm the visible motion and the state of the untouched actor.
5. Test a malformed edit and verify the previous decision still works. Restore the original file afterward.

## Lineage and distribution

This repository is a GitHub fork of [DCC Studios’ Fallout 4 Open Animation Replacer v1.1.17](https://github.com/DCCStudios/F4-OpenAnimationReplacer/tree/f7e0df99247176f01858d2c9303128814b6ae2dc). The Starfield port was undertaken with permission from the original author. Earlier branches and tags retain their original targets and history.

All dependencies and upstream material retain their respective terms. This source tree includes no game binaries, test master, models or motion files. Permission to port the project grants no additional rights to redistribute those resources. Review the [dependency notices](BUILD.md#reproduce-the-windows-x64-dll-on-linux) before distributing a build.
