using System;
using System.Collections.Generic;
using System.Reflection;
using HarmonyLib;
using UnityEngine;

namespace DevImproved;

/// <summary>
/// Shows the map at another time of day with the game's own lighting and sky. The game's real clock keeps
/// running underneath, because it also decides things other players share, such as which critters spawn.
/// </summary>
internal static class DayTime
{
	private const int Slots = BetterDayNightManager.TIME_OF_DAY_COUNT;

	private const string ProgressId = "_GT_DayCycleTimeProgress";

	private static Harmony? _harmony;

	private static Action<BetterDayNightManager, int, int>? _changeMaps;

	private static Action<BetterDayNightManager, float>? _changeLerps;

	private static Action<BetterDayNightManager, string>? _setName;

	private static BetterDayNightManager? _shownBy;

	private static bool _on;

	private static bool _failed;

	/// <summary>Lightning borrows the lighting for a moment.</summary>
	private static bool _flash;

	/// <summary>The lighting being faded from; the next slot is the one being faded to.</summary>
	private static int _slot;

	private static float _fade;

	/// <summary>How far through the day it is, from 0 to 1. Moves the moon.</summary>
	private static float _progress;

	/// <param name="time">The game's time slot, 0 to 10, with how far it has faded to the next one.</param>
	public static void Show(float time)
	{
		BetterDayNightManager clock = BetterDayNightManager.instance;
		if (_failed || clock == null || !Prepare())
		{
			return;
		}
		int slot = Mathf.FloorToInt(time) % Slots;
		bool moved = !_on || _shownBy != clock || slot != _slot;
		_on = true;
		_shownBy = clock;
		_slot = slot;
		_fade = Mathf.Repeat(time, 1f);
		_progress = Progress(clock);
		if (moved && !_flash)
		{
			_changeMaps!(clock, slot, (slot + 1) % Slots);
		}
		if (!_flash)
		{
			_changeLerps!(clock, _fade);
		}
		Shader.SetGlobalFloat(ProgressId, _progress);
	}

	/// <summary>Back to the game's own time.</summary>
	public static void Restore()
	{
		if (!_on)
		{
			return;
		}
		_on = false;
		_shownBy = null;
		BetterDayNightManager clock = BetterDayNightManager.instance;
		if (clock != null && !_flash)
		{
			_changeMaps!(clock, clock.currentTimeIndex, (clock.currentTimeIndex + 1) % Slots);
			_changeLerps!(clock, clock.currentLerp);
			Shader.SetGlobalFloat(ProgressId, clock.NormalizedTimeOfDay);
		}
	}

	public static void Release()
	{
		Restore();
		_harmony?.UnpatchSelf();
		_harmony = null;
	}

	// The slots aren't equally long.
	private static float Progress(BetterDayNightManager clock)
	{
		double[] lengths = clock.timeOfDayRange;
		double before = 0.0, all = 0.0;
		for (int i = 0; i < lengths.Length; i++)
		{
			before += i < _slot ? lengths[i] : i == _slot ? lengths[i] * _fade : 0.0;
			all += lengths[i];
		}
		return all > 0.0 ? (float)(before / all) : 0f;
	}

	/// <summary>Nothing in the game is changed until the time changer is used.</summary>
	private static bool Prepare()
	{
		if (_harmony != null)
		{
			return true;
		}
		Type clock = typeof(BetterDayNightManager);
		Type[] slots = { typeof(int), typeof(int) };
		Harmony harmony = new Harmony(PluginInfo.Guid + ".time");
		try
		{
			MethodInfo maps = AccessTools.DeclaredMethod(clock, "ChangeMaps", slots) ?? throw new MissingMethodException("ChangeMaps");
			MethodInfo lerps = AccessTools.DeclaredMethod(clock, "ChangeLerps", new[] { typeof(float) }) ?? throw new MissingMethodException("ChangeLerps");
			_changeMaps = AccessTools.MethodDelegate<Action<BetterDayNightManager, int, int>>(maps);
			_changeLerps = AccessTools.MethodDelegate<Action<BetterDayNightManager, float>>(lerps);
			harmony.Patch(maps, prefix: Own(nameof(PickMaps)));
			harmony.Patch(AccessTools.DeclaredMethod(clock, "PopulateAllLightmaps", slots), prefix: Own(nameof(PickLightmaps)));
			harmony.Patch(lerps, prefix: Own(nameof(PickFade)));
		}
		catch (Exception ex)
		{
			_failed = true;
			harmony.UnpatchSelf();
			Part.Time.Lose(ex.Message);
			return false;
		}
		_harmony = harmony;
		// Extras: without one of these the map still changes.
		Try(() => harmony.Patch(AccessTools.PropertyGetter(clock, nameof(BetterDayNightManager.NormalizedTimeOfDay)), postfix: Own(nameof(PickProgress))));
		Try(() => harmony.Patch(AccessTools.Method(typeof(SkyboxController), "UpdateTime"), postfix: Own(nameof(PickSky))));
		Try(() => _setName = AccessTools.MethodDelegate<Action<BetterDayNightManager, string>>(
			AccessTools.PropertySetter(clock, nameof(BetterDayNightManager.currentTimeOfDay))));
		foreach ((string type, string method) in new[]
		{
			("Campfire", "SliceUpdate"), ("TimeOfDayDependentAudio", "UpdateTimeOfDay"), ("VoxelMaterialManager", "Update")
		})
		{
			Try(() => harmony.Patch(AccessTools.Method(AccessTools.TypeByName(type), method), prefix: Own(nameof(Pretend)), finalizer: Own(nameof(StopPretending))));
		}
		return true;
	}

	private static HarmonyMethod Own(string name) => new HarmonyMethod(typeof(DayTime), name);

	private static void Try(Action action)
	{
		try
		{
			action();
		}
		catch (Exception ex)
		{
			Log.Warn("Part of the time changer is unavailable in this game version: " + ex.Message);
		}
	}

	private static void PickMaps(ref int fromIndex, ref int toIndex)
	{
		// Anything past the times of day is lightning.
		_flash = fromIndex >= Slots || toIndex >= Slots;
		PickLightmaps(ref fromIndex, ref toIndex);
	}

	private static void PickLightmaps(ref int fromIndex, ref int toIndex)
	{
		if (!_on)
		{
			return;
		}
		if (fromIndex < Slots)
		{
			fromIndex = _slot;
		}
		if (toIndex < Slots)
		{
			toIndex = (_slot + 1) % Slots;
		}
	}

	private static void PickFade(ref float newLerp)
	{
		if (_on && !_flash)
		{
			newLerp = _fade;
		}
	}

	private static void PickProgress(ref float __result)
	{
		if (_on)
		{
			__result = _progress;
		}
	}

	private static void PickSky(ref float ____currentTime)
	{
		if (_on)
		{
			____currentTime = _progress;
		}
	}

	// Campfires, ambient sounds and terrain light read the clock directly, so it shows them the chosen time while they do.
	private static void Pretend(out (BetterDayNightManager? clock, int slot, float fade, string name) __state)
	{
		__state = _on ? Part.Time.Get(0, _ => Swap(), default) : default;
	}

	private static (BetterDayNightManager? clock, int slot, float fade, string name) Swap()
	{
		BetterDayNightManager clock = BetterDayNightManager.instance;
		if (clock == null)
		{
			return default;
		}
		var real = (clock, clock.currentTimeIndex, clock.currentLerp, clock.currentTimeOfDay);
		clock.currentTimeIndex = _slot;
		clock.currentLerp = _fade;
		_setName?.Invoke(clock, clock.dayNightLightmapNames[_slot]);
		return real;
	}

	// A finalizer runs even if the game's method throws, so the real clock is always put back.
	private static void StopPretending((BetterDayNightManager? clock, int slot, float fade, string name) __state)
	{
		if (__state.clock is not null)
		{
			Part.Time.Run(__state, PutBack);
		}
	}

	private static void PutBack((BetterDayNightManager? clock, int slot, float fade, string name) real)
	{
		real.clock!.currentTimeIndex = real.slot;
		real.clock.currentLerp = real.fade;
		_setName?.Invoke(real.clock, real.name);
	}
}
