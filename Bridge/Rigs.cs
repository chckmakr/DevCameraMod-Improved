using System;
using System.Collections.Generic;
using System.Reflection;
using HarmonyLib;
using Unity.Jobs;
using UnityEngine;

namespace DevImproved;

/// <summary>Reads players' bones after the game has posed them and writes back what the core made of them.</summary>
[DefaultExecutionOrder(10000)]
internal sealed unsafe class Rigs : MonoBehaviour
{
	private static Rigs? _instance;

	private static FieldInfo? _stamp;

	public IntPtr App;

	private Harmony? _harmony;

	private FieldInfo? _jobHandle;

	private readonly List<AccessTools.FieldRef<VRRig, object>> _holds = new List<AccessTools.FieldRef<VRRig, object>>();

	private readonly List<AccessTools.FieldRef<VRRig, float>> _blends = new List<AccessTools.FieldRef<VRRig, float>>();

	private readonly Dictionary<VRRig, Transform[]> _fingers = new Dictionary<VRRig, Transform[]>();

	private void Awake()
	{
		_instance = this;
		Part.Extras.Run(this, rigs => rigs._jobHandle = AccessTools.Field(typeof(VRRigJobManager), "jobHandle"), Needs.Jobs);
		foreach (string name in new[] { "currentRopeSwing", "currentHoldParent", "mountedMonkeBlock", "mountedMovingSurface" })
		{
			AddField(_holds, name, field => !field.FieldType.IsValueType);
		}
		foreach (string name in new[] { "LocalTrajectoryOverrideBlend", "localGrabOverrideBlend" })
		{
			AddField(_blends, name, field => field.FieldType == typeof(float));
		}
		try
		{
			MethodInfo read = AccessTools.Method(typeof(VRRig), "SerializeReadShared") ?? throw new MissingMethodException("SerializeReadShared");
			ParameterInfo[] parameters = read.GetParameters();
			_stamp = parameters.Length > 0 ? AccessTools.Field(parameters[0].ParameterType, "serverTimeStamp") : null;
			_harmony = new Harmony(PluginInfo.Guid + ".rigpose");
			_harmony.Patch(read, postfix: new HarmonyMethod(typeof(Rigs), nameof(Received)));
		}
		catch (Exception ex)
		{
			Log.Warn("Player smoothing works without network times in this game version: " + ex.Message);
		}
	}

	private static void AddField<T>(List<AccessTools.FieldRef<VRRig, T>> list, string name, Predicate<FieldInfo> fits)
	{
		try
		{
			FieldInfo field = AccessTools.Field(typeof(VRRig), name);
			if (field != null && !field.IsStatic && fits(field))
			{
				list.Add(AccessTools.FieldRefAccess<VRRig, T>(field));
			}
		}
		catch (Exception ex)
		{
			Log.Warn("Field " + name + " unavailable: " + ex.Message);
		}
	}

	private void OnDestroy()
	{
		_instance = null;
		_harmony?.UnpatchSelf();
	}

	private static NativeSample Sent(VRRig rig, double time)
	{
		return new NativeSample
		{
			Time = time,
			Body = rig.syncPos,
			BodyRotation = rig.syncRotation,
			Head = rig.head.syncRotation,
			Left = rig.leftHand.syncPos,
			LeftRotation = rig.leftHand.syncRotation,
			Right = rig.rightHand.syncPos,
			RightRotation = rig.rightHand.syncRotation
		};
	}

	// This runs inside the game's own code, so nothing may go wrong here.
	private static void Received(VRRig __instance, object[] __args)
	{
		Part.Smoothing.Run((__instance, __args), got => Take(got.__instance, got.__args), Needs.Bones);
	}

	private static void Take(VRRig __instance, object[] __args)
	{
		if (_instance == null || _instance.App == IntPtr.Zero || !_instance._smoothing || __instance == null)
		{
			return;
		}
		try
		{
			// Without a server time the core uses the time of arrival.
			double time = _stamp != null && __args != null && __args.Length > 0 && __args[0] != null && _stamp.GetValue(__args[0]) is double stamp ? stamp : 0.0;
			NativeSample sample = Sent(__instance, time);
			Native.di_rig_receive(_instance.App, __instance.GetInstanceID(), Part.Extras.Get(__instance, Owners.Actor, -1, Needs.Owner), &sample, Time.unscaledTimeAsDouble);
		}
		catch (Exception ex) when (!Part.IsGone(ex))
		{
			// A pose that can't be read is skipped. The next one follows right after.
		}
	}

	private bool _smoothing;

	private bool _smoothingSelf;

	public void Use(OutputFlags flags)
	{
		_smoothing = (flags & OutputFlags.SmoothOthers) != 0;
		_smoothingSelf = (flags & OutputFlags.SmoothSelf) != 0;
	}

	private void LateUpdate()
	{
		if (App == IntPtr.Zero)
		{
			return;
		}
		if (_smoothing)
		{
			Part.Smoothing.Run(this, rigs => rigs.SmoothOthers(), Needs.Bones);
		}
		if (_smoothingSelf)
		{
			Part.Smoothing.Run(this, rigs => rigs.SmoothSelf(), Needs.Bones);
		}
	}

	private void SmoothOthers()
	{
		Part.Extras.Run(this, me => me.CompleteTransformJob(), Needs.Jobs);
		VRRig? own = Game.OwnRig;
		IReadOnlyList<VRRig>? rigs = Game.Rigs;
		for (int i = 0; rigs != null && i < rigs.Count; i++)
		{
			VRRig rig = rigs[i];
			if (rig != null && rig != own && !Game.IsOwn(rig) && rig.gameObject.activeInHierarchy
				&& rig.head?.rigTarget != null && rig.leftHand?.rigTarget != null && rig.rightHand?.rigTarget != null)
			{
				try
				{
					Smooth(rig);
				}
				catch (Exception ex) when (!Part.IsGone(ex))
				{
					// Its bones were replaced. They are looked up again next frame.
					_fingers.Remove(rig);
				}
			}
		}
	}

	private void Smooth(VRRig rig)
	{
		Transform body = rig.transform;
		Transform head = rig.head.rigTarget;
		Transform left = rig.leftHand.rigTarget;
		Transform right = rig.rightHand.rigTarget;
		if (!_fingers.TryGetValue(rig, out Transform[] bones))
		{
			_fingers[rig] = bones = Part.Extras.Get(rig, Fingers, Array.Empty<Transform>(), Needs.Fingers);
		}
		Quaternion* fingers = stackalloc Quaternion[bones.Length + 1];
		for (int i = 0; i < bones.Length; i++)
		{
			fingers[i] = bones[i].localRotation;
		}
		NativeRemotePose pose = new NativeRemotePose
		{
			Now = new NativeSample
			{
				Body = body.position,
				BodyRotation = body.rotation,
				Head = head.localRotation,
				Left = left.localPosition,
				LeftRotation = left.localRotation,
				Right = right.localPosition,
				RightRotation = right.localRotation
			},
			Sent = Sent(rig, 0.0),
			HeadOffset = rig.headBodyOffset,
			ScaleFactor = rig.scaleFactor,
			Size = body.lossyScale.x,
			LerpBody = rig.lerpValueBody,
			LerpFingers = rig.lerpValueFingers,
			Fingers = fingers,
			FingerCount = bones.Length
		};
		if (Native.di_rig_remote(App, rig.GetInstanceID(), &pose, IsSpecialState(rig) ? 1 : 0, Time.unscaledTimeAsDouble, Time.unscaledDeltaTime) == 0)
		{
			return;
		}
		body.SetPositionAndRotation(pose.Now.Body, pose.Now.BodyRotation);
		head.localPosition = pose.HeadPosition;
		head.localRotation = pose.Now.Head;
		left.localPosition = pose.Now.Left;
		left.localRotation = pose.Now.LeftRotation;
		right.localPosition = pose.Now.Right;
		right.localRotation = pose.Now.RightRotation;
		for (int i = 0; i < bones.Length; i++)
		{
			bones[i].localRotation = fingers[i];
		}
	}

	private void SmoothSelf()
	{
		VRRig? rig = Game.OwnRig;
		if (rig == null || rig.head?.rigTarget == null || rig.leftHand?.rigTarget == null || rig.rightHand?.rigTarget == null)
		{
			return;
		}
		Transform body = rig.transform;
		Transform head = rig.head.rigTarget;
		Transform left = rig.leftHand.rigTarget;
		Transform right = rig.rightHand.rigTarget;
		NativeSelfPose pose = new NativeSelfPose
		{
			Body = body.position,
			BodyRotation = body.rotation,
			Head = head.position,
			HeadRotation = head.rotation,
			Left = left.position,
			LeftRotation = left.rotation,
			Right = right.position,
			RightRotation = right.rotation
		};
		if (Native.di_rig_own(App, &pose, Time.unscaledTimeAsDouble, Time.unscaledDeltaTime, Time.frameCount) == 0)
		{
			return;
		}
		body.SetPositionAndRotation(pose.Body, pose.BodyRotation);
		head.SetPositionAndRotation(pose.Head, pose.HeadRotation);
		left.SetPositionAndRotation(pose.Left, pose.LeftRotation);
		right.SetPositionAndRotation(pose.Right, pose.RightRotation);
	}

	private static Transform[] Fingers(VRRig rig)
	{
		List<Transform> bones = new List<Transform>
		{
			rig.leftIndex?.fingerBone1!, rig.leftIndex?.fingerBone2!, rig.leftIndex?.fingerBone3!,
			rig.leftMiddle?.fingerBone1!, rig.leftMiddle?.fingerBone2!, rig.leftMiddle?.fingerBone3!,
			rig.leftThumb?.fingerBone1!, rig.leftThumb?.fingerBone2!,
			rig.rightIndex?.fingerBone1!, rig.rightIndex?.fingerBone2!, rig.rightIndex?.fingerBone3!,
			rig.rightMiddle?.fingerBone1!, rig.rightMiddle?.fingerBone2!, rig.rightMiddle?.fingerBone3!,
			rig.rightThumb?.fingerBone1!, rig.rightThumb?.fingerBone2!
		};
		bones.RemoveAll(bone => bone == null);
		return bones.ToArray();
	}

	private void CompleteTransformJob()
	{
		VRRigJobManager manager = VRRigJobManager.Instance;
		if (manager != null && _jobHandle?.GetValue(manager) is JobHandle { IsCompleted: false } job)
		{
			job.Complete();
		}
	}

	private static readonly Link<VRRig, bool> SubscriptionZone = new Link<VRRig, bool>(
		Part.Extras, "InOverrideSubscriptionZone", rig => rig.InOverrideSubscriptionZone, false);

	// Riding a rope, being held, mounted, etc.: the game drives the pose, so leave it alone.
	private bool IsSpecialState(VRRig rig)
	{
		if (SubscriptionZone.Get(rig))
		{
			return true;
		}
		foreach (AccessTools.FieldRef<VRRig, object> field in _holds)
		{
			if (field(rig) is UnityEngine.Object held && held != null)
			{
				return true;
			}
		}
		foreach (AccessTools.FieldRef<VRRig, float> field in _blends)
		{
			if (field(rig) > 0f)
			{
				return true;
			}
		}
		return false;
	}

	/// <summary>How far the ground is in a direction, or a negative number when nothing is there.</summary>
	public static float GroundDistance(Vector3* from, Vector3* direction, float distance)
	{
		return Part.Extras.Get((*from, *direction, distance), ray =>
			Physics.Raycast(ray.Item1, ray.Item2, out RaycastHit hit, ray.distance, Gorilla.Walls, QueryTriggerInteraction.Ignore) ? hit.distance : -1f, -1f, Needs.Gorilla);
	}
}
