using System;
using System.Collections;
using System.Collections.Generic;
using System.IO;
using BepInEx;
using UnityEngine;
using UnityEngine.InputSystem;

namespace DevImproved;

/// <summary>
/// The part BepInEx can load. The mod itself is written in Rust (core/src): this tells it what the game
/// looks like (World.cs) and does what it answers, here and in Overlay.cs, Board.cs, Rigs.cs and DayTime.cs.
/// </summary>
[BepInPlugin(PluginInfo.Guid, PluginInfo.Name, PluginInfo.Version)]
public sealed unsafe partial class Plugin : BaseUnityPlugin
{
	private const string RigPrefs = "DevImprovedCastRig_Settings";

	private IntPtr _app;

	private Camera _camera = null!;

	private Transform _cameraHome = null!;

	private Behaviour? _virtualCamera;

	private AudioListener? _playerListener;

	private AudioListener? _cameraListener;

	private AudioClip? _type;

	private AudioClip? _click;

	private Board? _board;

	private Overlay _overlay = null!;

	private Rigs? _rigs;

	private readonly int[] _masks = new int[2];

	private OutputFlags _was;

	private float _nextComplaint;

	// Kept in fields, or they would be collected while Rust still has them.
	private readonly GroundCallback _ground = Rigs.GroundDistance;

	private readonly BlockedCallback _blocked = IsBlocked;

	private readonly ClipboardCallback _clipboard = ReadClipboard;

	private MeasureCallback _measure = null!;

	private void Awake()
	{
		// Everything is drawn from a finished list, so Unity's layout pass isn't needed.
		useGUILayout = false;
		StartCoroutine(WaitForGame());
	}

	private IEnumerator WaitForGame()
	{
		if (Needs.Basics.Missing != null)
		{
			Log.Error("This version of Gorilla Tag no longer has " + Needs.Basics.Missing + ", so DevImproved stays off until it is updated.");
			yield break;
		}
		WaitForSecondsRealtime wait = new WaitForSecondsRealtime(0.5f);
		float late = Time.realtimeSinceStartup + 180f;
		while (!Part.Camera.Get(0, _ => Game.Ready(), false))
		{
			if (Time.realtimeSinceStartup > late)
			{
				late = float.PositiveInfinity;
				Log.Warn("Still waiting for the game's player and camera. If the game was just updated, the mod may need an update too.");
			}
			yield return wait;
		}
		yield return new WaitForSecondsRealtime(1f);
		try
		{
			Begin();
		}
		catch (Exception ex)
		{
			Log.Error("DevImproved could not start: " + ex);
		}
	}

	private void Begin()
	{
		string folder = Path.GetDirectoryName(typeof(Plugin).Assembly.Location) ?? ".";
		Native.Load(Path.Combine(Paths.CachePath, "DevImproved"));
		CheckGame();

		GameObject thirdPerson = Game.CameraRoot!;
		_camera = thirdPerson.GetComponentInChildren<Camera>();
		_cameraHome = thirdPerson.transform;
		// By name, because the game can move to a newer Cinemachine at any time.
		_virtualCamera = Array.Find(_camera.GetComponentsInChildren<Behaviour>(), b => b.GetType().Name is "CinemachineVirtualCamera" or "CinemachineCamera");
		DontDestroyOnLoad(_camera);
		if (_virtualCamera != null)
		{
			DontDestroyOnLoad(_virtualCamera);
		}
		Camera view = Game.View!;
		_masks[0] = view.cullingMask;
		_masks[1] = _camera.cullingMask;
		_playerListener = view.GetComponentInChildren<AudioListener>();
		_cameraListener = _camera.gameObject.AddComponent<AudioListener>();
		_cameraListener.enabled = false;
		Part.Board.Run(this, plugin => plugin.LoadAssets());
		_overlay = new Overlay(folder, _board);
		_measure = _overlay.Measure;
		Part.Mic.Run(this, plugin => plugin.InitializeMic(), Needs.Mic);

		NativeHost host = new NativeHost
		{
			Ground = Pointer(_ground),
			Blocked = Pointer(_blocked),
			Measure = Pointer(_measure),
			Clipboard = Pointer(_clipboard)
		};
		string documents = Environment.GetFolderPath(Environment.SpecialFolder.MyDocuments);
		string rig = PlayerPrefs.GetString(RigPrefs, "");
		fixed (char* path = documents)
		fixed (char* json = rig)
		{
			_app = Native.di_create(&host, path, documents.Length, json, rig.Length);
		}
		if (_app == IntPtr.Zero)
		{
			throw new InvalidOperationException("The core failed to start");
		}
		_was = OutputFlags.Camera | OutputFlags.VirtualCamera;
		GameObject rigs = new GameObject("DevImprovedRigTools");
		DontDestroyOnLoad(rigs);
		_rigs = rigs.AddComponent<Rigs>();
		_rigs.App = _app;
		Log.Info("DevImproved " + PluginInfo.Version + " is running");
	}

	private void LoadAssets()
	{
		using Stream assets = typeof(Plugin).Assembly.GetManifestResourceStream("DevImproved.Resources.assets")!;
		AssetBundle bundle = AssetBundle.LoadFromStream(assets);
		_type = bundle.LoadAsset<AudioClip>("click");
		_click = bundle.LoadAsset<AudioClip>("button");
		_board = new Board(Instantiate(bundle.LoadAsset<GameObject>("DevCameraUI")));
	}

	// ---- Living with game updates

	private int _changes;

	private int _lost = -1;

	/// <summary>Compares the game with the version this was built for, for the menu and the log.</summary>
	private void CheckGame()
	{
		List<string> missing = ByName.FindMissing(out int count);
		_changes = missing.Count;
		Log.Info($"Gorilla Tag {Application.version}: {count - missing.Count} of {count} links to the game match");
		foreach (string name in missing)
		{
			Log.Warn("Not in this game version: " + name);
		}
	}

	private void ReportLost()
	{
		if (_lost == Part.Lost.Count)
		{
			return;
		}
		for (int i = Math.Max(_lost, 0); i < Part.Lost.Count; i++)
		{
			Notify("The game changed: " + Part.Lost[i] + " may not work");
		}
		_lost = Part.Lost.Count;
		string status = $"{Application.version}\n{_changes}\n{string.Join("\n", Part.Lost)}";
		fixed (char* pointer = status)
		{
			Native.di_status(_app, pointer, status.Length);
		}
	}

	private static IntPtr Pointer(Delegate callback) => System.Runtime.InteropServices.Marshal.GetFunctionPointerForDelegate(callback);

	private void Update()
	{
		if (_app == IntPtr.Zero || _camera == null)
		{
			return;
		}
		NativeOutput output;
		fixed (NativePlayer* players = _players)
		fixed (NativePlayer* own = &_own)
		fixed (char* pool = _pool)
		fixed (NativeWorld* world = &_world)
		{
			ReadWorld();
			Point(players, own, pool);
			if (Native.di_update(_app, world, &output) == 0)
			{
				Complain("update");
				return;
			}
		}
		for (int i = 0; i < output.Count; i++)
		{
			Run(ref output.Commands[i]);
		}
		Apply(ref output);
		ReportLost();
	}

	private void FixedUpdate()
	{
		if (_app == IntPtr.Zero || _camera == null)
		{
			return;
		}
		NativeStep step;
		fixed (NativePlayer* players = _players)
		fixed (NativePlayer* own = &_own)
		fixed (char* pool = _pool)
		fixed (NativeWorld* world = &_world)
		{
			RefreshWorld();
			Point(players, own, pool);
			if (Native.di_step(_app, world, &step) == 0)
			{
				Complain("camera");
				return;
			}
		}
		MoveCamera(ref step);
		if (step.Flying != 0)
		{
			Part.Fly.Run(step.Velocity, Gorilla.Move, Needs.Gorilla);
		}
	}

	private void OnGUI()
	{
		if (_app == IntPtr.Zero || _camera == null || Event.current.type != EventType.Repaint)
		{
			return;
		}
		// Unity can ask for more than one repaint in a frame. The list stays good until the next one is made.
		if (_overlay.Frame != Time.frameCount)
		{
			fixed (NativePlayer* players = _players)
			fixed (NativePlayer* own = &_own)
			fixed (char* pool = _pool)
			fixed (NativeWorld* world = &_world)
			{
				RefreshWorld();
				Point(players, own, pool);
				NativeDrawList list;
				if (Native.di_draw(_app, world, &list) == 0)
				{
					Complain("menu");
					return;
				}
				_overlay.Take(list);
			}
		}
		_overlay.Draw();
	}

	private void OnDestroy()
	{
		if (_app == IntPtr.Zero)
		{
			return;
		}
		IntPtr app = _app;
		_app = IntPtr.Zero;
		if (_rigs != null)
		{
			_rigs.App = IntPtr.Zero;
			Destroy(_rigs.gameObject);
		}
		Part.Time.Run(0, _ => DayTime.Release(), Needs.Clock);
		Uncap(false, (_was & OutputFlags.Uncap) != 0);
		if ((_was & OutputFlags.Fly) != 0)
		{
			SetFly(false);
		}
		ReleaseMic();
		ReleaseWorld();
		_overlay.Release();
		Native.di_destroy(app);
	}

	private void Complain(string part)
	{
		if (Time.unscaledTime >= _nextComplaint)
		{
			_nextComplaint = Time.unscaledTime + 10f;
			Log.Error("Something went wrong in the core: " + part);
		}
	}

	private void Notify(string text)
	{
		fixed (char* pointer = text)
		{
			Native.di_notify(_app, pointer, text.Length);
		}
	}

	// ---- Doing what the core answers

	private void Run(ref NativeCommand command)
	{
		switch (command.Kind)
		{
		case CommandKind.Sound:
			Play(command.Argument == 0 ? _click : _type);
			break;
		case CommandKind.BoardText:
			_board?.SetText(command.Argument, Text(ref command));
			break;
		case CommandKind.BoardColor:
			_board?.SetColor(command.Argument, command.Color);
			break;
		case CommandKind.CameraHome:
			_camera.transform.SetParent(_cameraHome, worldPositionStays: false);
			Part.Extras.Run(0, _ => Rooms.StayConnected(), Needs.Rooms);
			break;
		case CommandKind.Join:
			Join(Text(ref command));
			break;
		case CommandKind.Leave:
			Part.Joining.Run(0, _ => Session.Leave(), Needs.Network);
			break;
		case CommandKind.Copy:
			GUIUtility.systemCopyBuffer = Text(ref command);
			break;
		case CommandKind.Log when command.Argument != 0:
			Log.Warn(Text(ref command));
			break;
		case CommandKind.Log:
			Log.Info(Text(ref command));
			break;
		case CommandKind.SaveRig:
			PlayerPrefs.SetString(RigPrefs, Text(ref command));
			break;
		}
	}

	private static string Text(ref NativeCommand command)
	{
		return command.Length > 0 ? new string(command.Text, 0, command.Length) : "";
	}

	private void Join(string code)
	{
		// Null when the game changed too much to try, which is reported on its own.
		if (Part.Joining.Get(code, c => (bool?)Rooms.Join(c), null, Needs.Rooms) == false)
		{
			Notify("The game doesn't allow that room name");
		}
	}

	private static void Play(AudioClip? clip)
	{
		if (clip != null)
		{
			Part.Sounds.Run(clip, Game.Play);
		}
	}

	private void Apply(ref NativeOutput output)
	{
		OutputFlags now = output.Flags;
		OutputFlags changed = now ^ _was;
		_was = now;
		_rigs?.Use(now);
		_board?.Show((now & OutputFlags.Board) != 0);
		if ((changed & OutputFlags.Camera) != 0)
		{
			_camera.gameObject.SetActive((now & OutputFlags.Camera) != 0);
		}
		if (_virtualCamera != null)
		{
			_virtualCamera.enabled = (now & OutputFlags.VirtualCamera) != 0;
		}
		if (_camera.cullingMask != _masks[output.Mask])
		{
			_camera.cullingMask = _masks[output.Mask];
		}
		if (_playerListener != null && _cameraListener != null)
		{
			bool camera = (now & OutputFlags.HearCamera) != 0;
			_playerListener.enabled = !camera;
			_cameraListener.enabled = camera;
		}
		if ((changed & OutputFlags.MicMuted) != 0)
		{
			Part.Mic.Run((now & OutputFlags.MicMuted) != 0, SetMic, Needs.Mic);
		}
		if ((changed & OutputFlags.Fly) != 0)
		{
			SetFly((now & OutputFlags.Fly) != 0);
		}
		if (output.Turn != 0f)
		{
			Part.Fly.Run(output.Turn, Gorilla.Turn, Needs.Gorilla);
		}
		if ((now & OutputFlags.Time) != 0)
		{
			Part.Time.Run(output.Time, DayTime.Show, Needs.Clock);
		}
		else
		{
			Part.Time.Run(0, _ => DayTime.Restore(), Needs.Clock);
		}
		Uncap((now & OutputFlags.Uncap) != 0, (changed & OutputFlags.Uncap) != 0);
	}

	private void MoveCamera(ref NativeStep step)
	{
		Transform camera = _camera.transform;
		_camera.nearClipPlane = step.Near;
		_camera.fieldOfView = step.Fov;
		if (step.Parent == NativeStep.Home)
		{
			if (camera.parent != _cameraHome)
			{
				camera.SetParent(_cameraHome, worldPositionStays: false);
			}
		}
		else if (step.Parent != NativeStep.Keep)
		{
			int handle = step.Parent;
			int index = _rigList.FindIndex(rig => rig != null && rig.GetInstanceID() == handle);
			if (index < 0)
			{
				return;
			}
			camera.SetParent(Game.Head(_rigList[index])!.transform, worldPositionStays: true);
		}
		if (step.Moved == 0)
		{
			return;
		}
		if (step.Local != 0)
		{
			camera.localPosition = step.Position;
			camera.localRotation = step.Rotation;
		}
		else
		{
			camera.SetPositionAndRotation(step.Position, step.Rotation);
		}
	}

	private void SetFly(bool on)
	{
		Part.Fly.Run((on, this), a => Gorilla.SetFly(a.on, a.Item2), Needs.Gorilla);
		if (on)
		{
			Part.Extras.Run(0, _ => Rooms.StayConnected(), Needs.Rooms);
		}
	}

	private static int IsBlocked(Vector3* from, Vector3* to)
	{
		return Part.Extras.Get((*from, *to), line => Physics.Linecast(line.Item1, line.Item2, Gorilla.Walls, QueryTriggerInteraction.Ignore), false, Needs.Gorilla) ? 1 : 0;
	}

	private static int ReadClipboard(char* buffer, int length)
	{
		try
		{
			string text = GUIUtility.systemCopyBuffer ?? "";
			int count = Math.Min(text.Length, length);
			text.AsSpan(0, count).CopyTo(new Span<char>(buffer, count));
			return count;
		}
		catch
		{
			return 0;
		}
	}

	// ---- Frame rate

	private int _cap = -1;

	private int _vSync;

	private void Uncap(bool on, bool changed)
	{
		if (on)
		{
			// The game sets its limit again now and then, so this keeps looking. The latest one is put back later.
			if (changed || Application.targetFrameRate != -1)
			{
				_cap = Application.targetFrameRate;
				Application.targetFrameRate = -1;
			}
			if (changed || QualitySettings.vSyncCount != 0)
			{
				_vSync = QualitySettings.vSyncCount;
				QualitySettings.vSyncCount = 0;
			}
		}
		else if (changed)
		{
			Application.targetFrameRate = _cap;
			QualitySettings.vSyncCount = _vSync;
		}
	}
}