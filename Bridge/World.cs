using System;
using System.Collections.Generic;
using System.Text;
using BepInEx.Bootstrap;
using HarmonyLib;
using Photon.Pun;
using Photon.Voice.Unity;
using UnityEngine;
using UnityEngine.InputSystem;
using UnityEngine.InputSystem.Controls;
using UnityEngine.XR;

namespace DevImproved;

// Reads the game's state for the core.
public sealed unsafe partial class Plugin
{
	// The order of world.rs' Key. A key's place is its bit.
	private static readonly Key[] Keys =
	{
		Key.F1, Key.F2, Key.F3, Key.F4, Key.F5, Key.F6, Key.F7, Key.F8, Key.LeftCtrl, Key.RightCtrl,
		Key.Digit1, Key.Digit2, Key.Digit3, Key.Digit4, Key.Digit5, Key.Digit6, Key.Digit7, Key.Digit8, Key.Digit9, Key.Digit0,
		Key.F, Key.G, Key.H, Key.J, Key.V, Key.B, Key.N, Key.M, Key.T,
		Key.W, Key.A, Key.S, Key.D, Key.Q, Key.E, Key.LeftArrow, Key.RightArrow, Key.UpArrow, Key.DownArrow,
		Key.LeftShift, Key.Backspace, Key.Enter, Key.Escape
	};

	private const int ShiftBit = 39, MouseBit = 43, PadLeftBit = 44, PadRightBit = 45;

	private const string OldMicToggle = "ofx.mictoggle";

	private readonly List<VRRig> _rigList = new List<VRRig>();

	private NativePlayer[] _players = new NativePlayer[24];

	private NativePlayer _own;

	private bool _hasOwn;

	private char[] _pool = new char[4096];

	private int _poolUsed;

	private NativeWorld _world;

	private readonly StringBuilder _typed = new StringBuilder();

	private Keyboard? _keyboard;

	private void ReleaseWorld()
	{
		if (_keyboard != null)
		{
			_keyboard.onTextInput -= OnType;
			_keyboard = null;
		}
	}

	private void OnType(char character)
	{
		// Only a menu that is being typed in takes these, so they never pile up.
		if (_typed.Length < 64)
		{
			_typed.Append(character);
		}
	}

	private NativeText Pool(string? text)
	{
		int length = text?.Length ?? 0;
		if (length == 0 || _poolUsed + length > _pool.Length)
		{
			return default;
		}
		text!.CopyTo(0, _pool, _poolUsed, length);
		NativeText place = new NativeText { At = _poolUsed, Length = length };
		_poolUsed += length;
		return place;
	}

	private void Point(NativePlayer* players, NativePlayer* own, char* pool)
	{
		_world.Players = players;
		_world.Own = _hasOwn ? own : null;
		_world.Pool = pool;
	}

	/// <summary>Everything, once per rendered frame.</summary>
	private void ReadWorld()
	{
		_poolUsed = 0;
		ReadInput();
		ReadRoom();
		RefreshWorld();
		// Refreshing clears what was typed, so it only counts once.
		_world.Typed = Pool(_typed.ToString());
		_world.PoolLength = _poolUsed;
		_typed.Clear();
	}

	/// <summary>Only what moves: before each physics step and before drawing.</summary>
	private void RefreshWorld()
	{
		_world.Typed = default;
		_world.Time = Time.timeAsDouble;
		_world.RealTime = Time.unscaledTimeAsDouble;
		_world.Delta = Time.deltaTime;
		_world.RealDelta = Time.unscaledDeltaTime;
		_world.Frame = Time.frameCount;
		_world.Screen = new Vector2(Screen.width, Screen.height);
		_world.Fonts = _overlay.FontsReady();

		Transform camera = _camera.transform;
		bool active = _camera.isActiveAndEnabled;
		_world.Camera = camera.position;
		_world.CameraRotation = camera.rotation;
		_world.CameraAngles = camera.eulerAngles;
		_world.Near = _camera.nearClipPlane;
		_world.Fov = _camera.fieldOfView;
		_world.ToScreen = _camera.projectionMatrix * _camera.worldToCameraMatrix;
		SetFlag(WorldFlags.Camera, active);

		(bool free, Vector3 velocity, float? yaw) = Part.Fly.Get(0, _ =>
		{
			Rigidbody? body = Gorilla.Body;
			return (body != null && !body.isKinematic, body != null ? body.linearVelocity : Vector3.zero, Gorilla.HeadYaw);
		}, default, Needs.Gorilla);
		SetFlag(WorldFlags.Body, free);
		_world.Velocity = velocity;
		// Forward is where the desktop view looks, or the gorilla's own view when that camera is off.
		_world.ViewYaw = active || yaw == null ? camera.eulerAngles.y : yaw.Value;

		for (int i = 0; i < _world.PlayerCount; i++)
		{
			ReadPose(_rigList[i], ref _players[i]);
		}
		if (_hasOwn)
		{
			ReadPose(_ownRig, ref _own);
		}
	}

	private void SetFlag(WorldFlags flag, bool on)
	{
		_world.Flags = on ? _world.Flags | (uint)flag : _world.Flags & ~(uint)flag;
	}

	private void ReadInput()
	{
		Keyboard keyboard = Keyboard.current;
		if (keyboard != _keyboard)
		{
			if (_keyboard != null)
			{
				_keyboard.onTextInput -= OnType;
			}
			_keyboard = keyboard;
			if (keyboard != null)
			{
				keyboard.onTextInput += OnType;
			}
		}
		_world.Held = 0;
		_world.Pressed = 0;
		SetFlag(WorldFlags.Keyboard, keyboard != null);
		if (keyboard != null)
		{
			for (int i = 0; i < Keys.Length; i++)
			{
				AddKey(keyboard[Keys[i]], i);
			}
			AddKey(keyboard.rightShiftKey, ShiftBit);
			AddKey(keyboard.numpadEnterKey, Array.IndexOf(Keys, Key.Enter));
		}
		Mouse mouse = Mouse.current;
		_world.Scroll = 0f;
		if (mouse != null)
		{
			AddKey(mouse.leftButton, MouseBit);
			Vector2 position = mouse.position.ReadValue();
			_world.Mouse = new Vector2(position.x, Screen.height - position.y);
			float scroll = mouse.scroll.ReadValue().y;
			// Windows counts 120 for one notch, unless the Input System already divided it.
			_world.Scroll = Mathf.Abs(scroll) >= 20f ? scroll / 120f : scroll;
		}
		Gamepad pad = Gamepad.current;
		SetFlag(WorldFlags.Gamepad, pad != null);
		if (pad != null)
		{
			AddKey(pad.leftShoulder, PadLeftBit);
			AddKey(pad.rightShoulder, PadRightBit);
			_world.LeftStick = pad.leftStick.ReadValue();
			_world.RightStick = pad.rightStick.ReadValue();
		}
	}

	private void AddKey(ButtonControl key, int bit)
	{
		_world.Held |= key.isPressed ? 1UL << bit : 0;
		_world.Pressed |= key.wasPressedThisFrame ? 1UL << bit : 0;
	}

	private void ReadRoom()
	{
		(bool inRoom, int ping) = Part.Room.Get(0, _ => (PhotonNetwork.InRoom, PhotonNetwork.InRoom ? PhotonNetwork.GetPing() : 0), default, Needs.Photon);
		SetFlag(WorldFlags.InRoom, inRoom);
		_world.Ping = ping;
		SetFlag(WorldFlags.Headset, Part.Extras.Get(0, _ => XRSettings.isDeviceActive, false));
		SetFlag(WorldFlags.CanFly, Part.Fly.Get(0, _ => Session.CanFly, false, Needs.Network));
		_world.Joining = Part.Joining.Get(0, _ => Rooms.Joining, 0, Needs.Rooms);
		// When the game mode can't be read, tagged gorillas can still be told by their looks.
		Tagging.Mode mode = Part.Tags.Get(0, _ => Tagging.Read(), new Tagging.Mode { Infection = inRoom, Threshold = 4 }, Needs.Tagging);
		SetFlag(WorldFlags.Infection, mode.Infection);
		SetFlag(WorldFlags.TagOnly, mode.TagOnly);
		_world.Threshold = mode.Threshold;
		SetFlag(WorldFlags.MicReady, _micReady);
		SetFlag(WorldFlags.MicElsewhere, _micElsewhere);
		DateTime now = DateTime.Now;
		_world.Day = now.Year * 10000 + now.Month * 100 + now.Day;
		_world.Minute = now.Hour * 100 + now.Minute;

		_rigList.Clear();
		IReadOnlyList<VRRig>? active = Part.Players.Get(0, _ => Game.Rigs, null);
		for (int i = 0; active != null && i < active.Count && _rigList.Count < _players.Length; i++)
		{
			if (HasHead(active[i]))
			{
				ReadPlayer(active[i], ref _players[_rigList.Count]);
				_rigList.Add(active[i]);
			}
		}
		_world.PlayerCount = _rigList.Count;
		_ownRig = Part.Players.Get(0, _ => Game.OwnRig, null);
		_hasOwn = HasHead(_ownRig);
		if (_hasOwn)
		{
			ReadPlayer(_ownRig!, ref _own);
		}
	}

	private VRRig? _ownRig;

	private static bool HasHead(VRRig? rig)
	{
		return rig != null && Part.Players.Get(rig, Game.Head, null) != null;
	}

	private void ReadPlayer(VRRig rig, ref NativePlayer player)
	{
		player.Handle = rig.GetInstanceID();
		Owners.Info? owner = Part.Names.Get(rig, Owners.Read, null, Needs.Owner);
		player.Actor = owner?.Actor ?? -1;
		bool colored = Part.Tags.Get(rig, Game.IsColored, false);
		PlayerFlags flags = Part.Players.Get(rig, Game.IsOwn, false) ? PlayerFlags.Local : 0;
		flags |= colored ? PlayerFlags.Colored : 0;
		flags |= owner != null ? PlayerFlags.Owned : 0;
		flags |= Part.Tags.Get(rig, Tagging.IsInfected, colored, Needs.Tagging) ? PlayerFlags.Infected : 0;
		player.Flags = (uint)flags;
		player.TaggedBy = Part.Tags.Get(player.Actor, Tagging.TaggedBy, -1, Needs.Tagging);
		player.Hz = Part.Hz.Get(rig, Game.Hz, 0);
		player.Color = Part.Colors.Get(rig, Game.ColorOf, Color.white);
		player.Name = Pool(owner?.Name);
		player.Shown = Pool(Part.Names.Get(rig, Game.ShownName, null));
		player.Id = Pool(owner?.Id);
		player.Platform = Pool(Part.Platform.Get(rig, Owners.Platform, null, Needs.Owner));
	}

	private static void ReadPose(VRRig? rig, ref NativePlayer player)
	{
		GameObject? mesh = rig != null ? Part.Players.Get(rig, Game.Head, null) : null;
		if (mesh == null)
		{
			return;
		}
		Transform head = mesh.transform;
		Transform body = head.parent != null ? head.parent : head;
		player.Head = head.position;
		player.HeadRotation = head.rotation;
		player.Body = body.position;
		player.BodyRotation = body.rotation;
		player.Scale = rig!.transform.localScale.y;
		player.HeadScale = head.lossyScale.x;
	}

	// ---- Microphone, based on Mic Toggle 1.1.0 by sollie. Mutes it inside the game only.

	private static bool _micMuted;

	/// <summary>The separate Mic Toggle mod is installed too, and T can't belong to both.</summary>
	private bool _micElsewhere;

	private bool _micReady;

	private Harmony? _harmony;

	private void InitializeMic()
	{
		_micElsewhere = Chainloader.PluginInfos.ContainsKey(OldMicToggle);
		if (_micElsewhere)
		{
			Log.Warn("Mic Toggle is installed separately, so the built-in one is off. Remove MicToggle.dll to use it.");
			return;
		}
		try
		{
			_harmony = new Harmony(PluginInfo.Guid + ".mic");
			_harmony.Patch(AccessTools.PropertySetter(typeof(Recorder), nameof(Recorder.TransmitEnabled)),
				prefix: new HarmonyMethod(typeof(Plugin), nameof(BlockTransmit)));
			_micReady = true;
			Part.Extras.Run(_harmony, harmony => harmony.Patch(AccessTools.Method(typeof(GorillaTagger), "LateUpdate"),
				postfix: new HarmonyMethod(typeof(Plugin), nameof(StopMouth))));
		}
		catch (Exception ex)
		{
			Part.Mic.Lose(ex.Message);
		}
	}

	private void ReleaseMic()
	{
		_micMuted = false;
		_harmony?.UnpatchSelf();
	}

	// The game turns the mic back on every frame, so it has to be stopped there.
	private static void BlockTransmit(ref bool value)
	{
		value &= !_micMuted;
	}

	// Otherwise others would see the gorilla's mouth move while it is muted.
	private static void StopMouth(GorillaTagger __instance)
	{
		if (_micMuted)
		{
			// This runs inside the game's own code, so nothing may go wrong here.
			Part.Extras.Run(__instance, tagger => tagger.offlineVRRig.shouldSendSpeakingLoudness = false);
		}
	}

	private static void SetMic(bool muted)
	{
		_micMuted = muted;
		GorillaTagger? tagger = Game.Tagger;
		Recorder? recorder = tagger != null ? tagger.myRecorder : null;
		if (muted && recorder != null)
		{
			recorder.TransmitEnabled = false;
		}
	}
}
