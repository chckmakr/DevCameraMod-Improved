using System;
using System.Collections.Generic;
using GorillaLocomotion;
using GorillaNetworking;
using Photon.Pun;
using Photon.Realtime;
using UnityEngine;

namespace DevImproved;

// Every place where the mod touches the game, apart from DayTime.cs, Rigs.cs and the mic in World.cs.
// They are small classes on purpose: if the game removes a whole type, only the class that names it stops working.

/// <summary>The gorilla, the camera and the other players' bodies.</summary>
internal static class Game
{
	private static readonly Single<GorillaTagger> TaggerLink = new Single<GorillaTagger>(Part.Camera, "Instance", _ => GorillaTagger.Instance);

	private static readonly Link<GorillaTagger, GameObject?> CameraLink = new Link<GorillaTagger, GameObject?>(
		Part.Camera, "thirdPersonCamera", t => t.thirdPersonCamera, null, _ => FindCamera());

	private static readonly Link<GorillaTagger, VRRig?> OwnRigLink = new Link<GorillaTagger, VRRig?>(
		Part.Players, "offlineVRRig", t => t.offlineVRRig, null, t => t.GetComponentInChildren<VRRig>());

	private static readonly Link<VRRig, GameObject?> HeadLink = new Link<VRRig, GameObject?>(
		Part.Players, "headMesh", r => r.headMesh, null, HeadBone);

	private static readonly Link<object?, IReadOnlyList<VRRig>?> RigsLink = new Link<object?, IReadOnlyList<VRRig>?>(
		Part.Players, "ActiveRigs", _ => VRRigCache.ActiveRigs, null, _ => SearchRigs(), typeof(VRRig));

	private static readonly Link<VRRig, bool> IsLocalLink = new Link<VRRig, bool>(Part.Extras, "isLocal", r => r.isLocal, false);

	private static readonly Link<VRRig, bool> IsOfflineLink = new Link<VRRig, bool>(Part.Extras, "isOfflineVRRig", r => r.isOfflineVRRig, false);

	private static readonly Link<VRRig, int> MaterialLink = new Link<VRRig, int>(Part.Tags, "setMatIndex", r => r.setMatIndex, 0);

	private static readonly Link<VRRig, Material[]?> MaterialsLink = new Link<VRRig, Material[]?>(Part.Colors, "materialsToChangeTo", r => r.materialsToChangeTo, null);

	private static readonly Link<VRRig, string?> ShownNameLink = new Link<VRRig, string?>(Part.Names, "playerNameVisible", r => r.playerNameVisible, null, _ => null);

	private static readonly Link<VRRig, int> HzLink = new Link<VRRig, int>(Part.Hz, "fps", null, 0);

	private static readonly Link<VRRig, AudioSource?> SoundLink = new Link<VRRig, AudioSource?>(Part.Sounds, "tagSound", r => r.tagSound, null);

	private static VRRig[] _searched = Array.Empty<VRRig>();

	private static float _nextSearch;

	public static GorillaTagger? Tagger => TaggerLink.Get();

	public static VRRig? OwnRig => Tagger is GorillaTagger tagger && tagger != null ? OwnRigLink.Get(tagger) : null;

	public static IReadOnlyList<VRRig>? Rigs => RigsLink.Get(null);

	/// <summary>The object that holds the desktop camera.</summary>
	public static GameObject? CameraRoot => Tagger is GorillaTagger tagger && tagger != null ? CameraLink.Get(tagger) : null;

	public static bool Ready()
	{
		return OwnRig != null && CameraRoot is GameObject root && root != null && root.GetComponentInChildren<Camera>() != null
			&& View != null;
	}

	/// <summary>The headset's camera.</summary>
	public static Camera? View => Part.Fly.Get(0, _ => Gorilla.View, null, Needs.Gorilla) ?? Camera.main;

	public static GameObject? Head(VRRig rig) => HeadLink.Get(rig);

	public static bool IsOwn(VRRig rig) => IsLocalLink.Get(rig) || IsOfflineLink.Get(rig) || rig == OwnRig;

	/// <summary>The rig wears a tagged look.</summary>
	public static bool IsColored(VRRig rig) => MaterialLink.Get(rig) != 0;

	public static string? ShownName(VRRig rig) => ShownNameLink.Get(rig);

	public static int Hz(VRRig rig) => HzLink.Get(rig);

	public static Color ColorOf(VRRig rig)
	{
		Material[]? materials = MaterialsLink.Get(rig);
		return materials != null && materials.Length > 0 && materials[0] != null ? materials[0].color : new Color32(117, 28, 0, 255);
	}

	public static void Play(AudioClip clip)
	{
		AudioSource? speaker = OwnRig is VRRig rig && rig != null ? SoundLink.Get(rig) : null;
		if (speaker != null)
		{
			speaker.PlayOneShot(clip);
		}
	}

	private static GameObject? FindCamera()
	{
		Camera? camera = Array.Find(Resources.FindObjectsOfTypeAll<Camera>(), c => c.name == "Shoulder Camera" && c.gameObject.scene.IsValid());
		return camera == null ? null : camera.transform.parent != null ? camera.transform.parent.gameObject : camera.gameObject;
	}

	private static GameObject? HeadBone(VRRig rig) => Part.Players.Get(rig, HeadTarget, null, Needs.Bones);

	private static GameObject? HeadTarget(VRRig rig) => rig.head?.rigTarget != null ? rig.head.rigTarget.gameObject : null;

	private static IReadOnlyList<VRRig> SearchRigs()
	{
		if (Time.unscaledTime >= _nextSearch)
		{
			_nextSearch = Time.unscaledTime + 1f;
			_searched = UnityEngine.Object.FindObjectsByType<VRRig>(FindObjectsSortMode.None);
		}
		return _searched;
	}
}

/// <summary>Your own gorilla: its headset view, body and movement.</summary>
internal static class Gorilla
{
	private static readonly Single<GTPlayer> PlayerLink = new Single<GTPlayer>(Part.Fly, "Instance", _ => GTPlayer.Instance);

	private static readonly Link<GTPlayer, Rigidbody?> BodyLink = new Link<GTPlayer, Rigidbody?>(
		Part.Fly, "playerRigidBody", p => p.playerRigidBody, null, p => p.GetComponentInChildren<Rigidbody>());

	private static readonly Link<GTPlayer, Component?> HeadColliderLink = new Link<GTPlayer, Component?>(
		Part.Fly, "headCollider", p => p.headCollider, null, p => p.GetComponentInChildren<Camera>());

	private static readonly Link<GTPlayer, LayerMask> WallsLink = new Link<GTPlayer, LayerMask>(
		Part.Extras, "locomotionEnabledLayers", p => p.locomotionEnabledLayers, Physics.DefaultRaycastLayers);

	private static readonly Act<(GTPlayer player, UnityEngine.Object by)> GravityOff = new Act<(GTPlayer player, UnityEngine.Object by)>(
		// An empty override replaces gravity, so the gorilla hovers when no key is held. Without it, it sinks very slowly.
		Part.Extras, a => a.player.SetGravityOverride(a.by, _ => { }));

	private static readonly Act<(GTPlayer player, UnityEngine.Object by)> GravityOn = new Act<(GTPlayer player, UnityEngine.Object by)>(
		Part.Extras, a => a.player.UnsetGravityOverride(a.by));

	private static readonly Act<(GTPlayer player, float angle)> TurnAct = new Act<(GTPlayer player, float angle)>(
		Part.Fly, a => a.player.Turn(a.angle),
		a => ByName.Call(a.player, "Turn", a.angle));

	private static readonly Act<GTPlayer> StopAct = new Act<GTPlayer>(
		Part.Fly, p => p.SetPlayerVelocity(Vector3.zero), p => SetVelocity(p, Vector3.zero));

	public static GTPlayer? Player => PlayerLink.Get();

	/// <summary>The headset's camera.</summary>
	public static Camera? View => Player is GTPlayer player && player != null ? player.GetComponentInChildren<Camera>() : null;

	public static Rigidbody? Body => Player is GTPlayer player && player != null ? BodyLink.Get(player) : null;

	/// <summary>The way the gorilla itself looks.</summary>
	public static float? HeadYaw => Player is GTPlayer player && player != null && HeadColliderLink.Get(player) is Component head && head != null
		? head.transform.eulerAngles.y
		: null;

	public static int Walls => Player is GTPlayer player && player != null ? WallsLink.Get(player).value : 0;

	public static void Move(Vector3 velocity)
	{
		if (Player is GTPlayer player && player != null)
		{
			SetVelocity(player, velocity);
		}
	}

	private static void SetVelocity(GTPlayer player, Vector3 velocity)
	{
		Rigidbody? body = BodyLink.Get(player);
		if (body != null && !body.isKinematic)
		{
			body.linearVelocity = velocity;
		}
	}

	public static void Turn(float angle)
	{
		if (Player is GTPlayer player && player != null)
		{
			TurnAct.Run((player, angle));
		}
	}

	public static void SetFly(bool on, UnityEngine.Object by)
	{
		if (Player is not GTPlayer player || player == null)
		{
			return;
		}
		if (on)
		{
			GravityOff.Run((player, by));
		}
		else
		{
			GravityOn.Run((player, by));
			StopAct.Run(player);
		}
	}
}

/// <summary>Who a player is.</summary>
internal static class Owners
{
	private static readonly Link<VRRig, NetPlayer?> CreatorLink = new Link<VRRig, NetPlayer?>(Part.Names, "Creator", r => r.Creator, null);

	private static readonly Link<NetPlayer, int> ActorLink = new Link<NetPlayer, int>(Part.Names, "ActorNumber", p => p.ActorNumber, -1);

	private static readonly Link<NetPlayer, string?> NickLink = new Link<NetPlayer, string?>(Part.Names, "NickName", p => p.NickName, null);

	private static readonly Link<NetPlayer, string?> DefaultNameLink = new Link<NetPlayer, string?>(Part.Extras, "DefaultName", p => p.DefaultName, null);

	private static readonly Link<NetPlayer, string?> IdLink = new Link<NetPlayer, string?>(Part.Names, "UserId", p => p.UserId, null, _ => null);

	private static readonly Link<NetPlayer, string?> PlatformLink = new Link<NetPlayer, string?>(Part.Platform, "Platform", p => p.Platform, null, _ => null);

	private static readonly Link<NetPlayer, Player?> PlayerLink = new Link<NetPlayer, Player?>(Part.Platform, "GetPlayerRef", p => p.GetPlayerRef(), null);

	public struct Info
	{
		public int Actor;
		public string? Name, Id;
	}

	public static NetPlayer? Of(VRRig rig) => CreatorLink.Get(rig);

	public static int Actor(VRRig rig) => Of(rig) is NetPlayer player ? ActorLink.Get(player) : -1;

	public static Info? Read(VRRig rig)
	{
		if (Of(rig) is not NetPlayer player)
		{
			return null;
		}
		string? name = NickLink.Get(player);
		return new Info { Actor = ActorLink.Get(player), Name = string.IsNullOrEmpty(name) ? DefaultNameLink.Get(player) : name, Id = IdLink.Get(player) };
	}

	public static string? Platform(VRRig rig)
	{
		if (Of(rig) is not NetPlayer player)
		{
			return null;
		}
		// Read live: the property can arrive after the player does.
		string? platform = PlayerLink.Get(player)?.CustomProperties["platform"] as string;
		return string.IsNullOrEmpty(platform) ? PlatformLink.Get(player) : platform;
	}
}

/// <summary>Who is tagged, and by whom.</summary>
internal static class Tagging
{
	private static readonly Link<object?, GorillaGameManager?> ManagerLink = new Link<object?, GorillaGameManager?>(
		Part.Tags, "instance", _ => GorillaGameManager.instance, null, null, typeof(GorillaGameManager));

	private static readonly Link<GorillaTagManager, bool> TagOnlyLink = new Link<GorillaTagManager, bool>(Part.Extras, "isCurrentlyTag", m => m.isCurrentlyTag, false);

	private static readonly Link<GorillaTagManager, int> ThresholdLink = new Link<GorillaTagManager, int>(Part.Extras, "infectedModeThreshold", m => m.infectedModeThreshold, 4);

	private static readonly Link<GorillaGameManager, Dictionary<int, int>?> TaggersLink = new Link<GorillaGameManager, Dictionary<int, int>?>(
		Part.Tags, "lastTaggedActorNr", m => m.lastTaggedActorNr, null);

	private static GorillaTagManager? _infection;

	private static Dictionary<int, int>? _taggers;

	public struct Mode
	{
		public bool Infection, TagOnly;
		public int Threshold;
	}

	/// <summary>Once per frame, before the players.</summary>
	public static Mode Read()
	{
		_infection = ManagerLink.Get(null) as GorillaTagManager;
		if (_infection == null)
		{
			_infection = null;
			_taggers = null;
			return default;
		}
		_taggers = TaggersLink.Get(_infection);
		return new Mode { Infection = true, TagOnly = TagOnlyLink.Get(_infection), Threshold = ThresholdLink.Get(_infection) };
	}

	public static bool IsInfected(VRRig rig) => _infection != null && Owners.Of(rig) is NetPlayer player && _infection.IsInfected(player);

	public static int TaggedBy(int actor) => _taggers != null && _taggers.TryGetValue(actor, out int by) ? by : -1;
}

/// <summary>The connection to a room.</summary>
internal static class Session
{
	private static readonly Link<object?, NetworkSystem?> NetworkLink = new Link<object?, NetworkSystem?>(
		Part.Room, "Instance", _ => NetworkSystem.Instance, null, null, typeof(NetworkSystem));

	private static readonly Link<NetworkSystem, bool> InRoomLink = new Link<NetworkSystem, bool>(Part.Room, "InRoom", n => n.InRoom, true, _ => PhotonNetwork.InRoom);

	// When this can't be told apart any more, every room counts as public.
	private static readonly Link<NetworkSystem, bool> PrivateLink = new Link<NetworkSystem, bool>(Part.Fly, "SessionIsPrivate", n => n.SessionIsPrivate, false);

	/// <summary>Offline and private rooms only: flying in a public lobby would be cheating.</summary>
	public static bool CanFly => NetworkLink.Get(null) is NetworkSystem network && network != null && (!InRoomLink.Get(network) || PrivateLink.Get(network));

	public static void Leave() => LeaveAct.Run(NetworkSystem.Instance);

	private static readonly Act<NetworkSystem> LeaveAct = new Act<NetworkSystem>(
		Part.Joining, n => n.ReturnToSinglePlayer(), n => ByName.Call(n, "ReturnToSinglePlayer"));
}

/// <summary>Getting into a room.</summary>
internal static class Rooms
{
	private static readonly Link<object?, PhotonNetworkController?> ControllerLink = new Link<object?, PhotonNetworkController?>(
		Part.Joining, "Instance", _ => PhotonNetworkController.Instance, null, null, typeof(PhotonNetworkController));

	private static readonly Link<PhotonNetworkController, string?> StateLink = new Link<PhotonNetworkController, string?>(Part.Extras, "CurrentState", c => c.CurrentState(), "");

	private static readonly Act<PhotonNetworkController> StayAct = new Act<PhotonNetworkController>(Part.Extras, c => c.disableAFKKick = true);

	private static readonly Act<string> JoinAct = new Act<string>(Part.Joining,
		code => PhotonNetworkController.Instance.AttemptToJoinSpecificRoom(code, JoinType.Solo),
		code => ByName.Call(PhotonNetworkController.Instance, "AttemptToJoinSpecificRoom", code, JoinType.Solo));

	/// <summary>0 idle, 1 joining, 2 busy.</summary>
	public static int Joining
	{
		get
		{
			PhotonNetworkController? controller = ControllerLink.Get(null);
			return (controller != null ? StateLink.Get(controller) : "Initialization") switch
			{
				"JoiningPublicRoom" or "JoiningSpecificRoom" or "JoiningFriend" => 1,
				"Initialization" or "DeterminingPingsAndPlayerCount" => 2,
				_ => 0
			};
		}
	}

	public static void StayConnected()
	{
		PhotonNetworkController? controller = ControllerLink.Get(null);
		if (controller != null)
		{
			StayAct.Run(controller);
		}
	}

	/// <summary>False when the game doesn't allow the name.</summary>
	public static bool Join(string code)
	{
		if (!GorillaComputer.instance.CheckAutoBanListForName(code))
		{
			return false;
		}
		JoinAct.Run(code);
		return true;
	}
}
