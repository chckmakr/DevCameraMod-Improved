using System;
using System.ComponentModel;
using System.IO;
using System.Runtime.InteropServices;
using UnityEngine;

namespace DevImproved;

// These structs are shared with core/src/world.rs and core/src/rig.rs and must match them field for field.
// After changing one, raise ABI in world.rs and Native.Abi here.

[StructLayout(LayoutKind.Sequential)]
internal struct NativeText
{
	public int At, Length;
}

[StructLayout(LayoutKind.Sequential)]
internal struct NativePlayer
{
	public int Handle, Actor, TaggedBy;
	public uint Flags;
	public int Hz;
	public Color Color;
	public Vector3 Head;
	public Quaternion HeadRotation;
	public Vector3 Body;
	public Quaternion BodyRotation;
	public float Scale, HeadScale;
	public NativeText Name, Shown, Id, Platform;
}

[StructLayout(LayoutKind.Sequential)]
internal unsafe struct NativeWorld
{
	public double Time, RealTime;
	public ulong Held, Pressed;
	public NativePlayer* Players;
	public NativePlayer* Own;
	public char* Pool;
	public int PlayerCount, PoolLength;
	public NativeText Typed;
	public uint Flags;
	public int Frame;
	public float Delta, RealDelta;
	public Vector2 Screen, Mouse;
	public float Scroll;
	public Vector2 LeftStick, RightStick;
	public int Ping, Threshold, Joining, Day, Minute, Fonts;
	public Vector3 Camera;
	public Quaternion CameraRotation;
	public Vector3 CameraAngles;
	public float Near, Fov;
	public Matrix4x4 ToScreen;
	public float ViewYaw;
	public Vector3 Velocity;
}

[Flags]
internal enum WorldFlags : uint
{
	InRoom = 1, CanFly = 1 << 1, Infection = 1 << 2, TagOnly = 1 << 3, MicReady = 1 << 4, MicElsewhere = 1 << 5,
	Keyboard = 1 << 6, Gamepad = 1 << 7, Camera = 1 << 8, Body = 1 << 9, Headset = 1 << 10
}

[Flags]
internal enum PlayerFlags : uint
{
	Local = 1, Colored = 1 << 1, Infected = 1 << 2, Owned = 1 << 3
}

[Flags]
internal enum OutputFlags : uint
{
	Board = 1, Camera = 1 << 1, VirtualCamera = 1 << 2, HearCamera = 1 << 3, MicMuted = 1 << 4,
	Fly = 1 << 5, Time = 1 << 6, SmoothOthers = 1 << 7, SmoothSelf = 1 << 8, Uncap = 1 << 9
}

internal enum CommandKind
{
	Sound, BoardText, BoardColor, CameraHome, Join, Leave, Copy, Log, SaveRig
}

[StructLayout(LayoutKind.Sequential)]
internal unsafe struct NativeCommand
{
	public CommandKind Kind;
	public int Argument;
	public Color Color;
	public char* Text;
	public int Length;
}

[StructLayout(LayoutKind.Sequential)]
internal unsafe struct NativeOutput
{
	public NativeCommand* Commands;
	public int Count;
	public OutputFlags Flags;
	public int Mask;
	public float Turn;
	public float Time;
}

[StructLayout(LayoutKind.Sequential)]
internal struct NativeStep
{
	// Never the ID of a real object.
	public const int Home = int.MinValue, Keep = int.MinValue + 1;

	public int Parent, Moved, Local, Flying;
	public Vector3 Position;
	public Quaternion Rotation;
	public float Near, Fov;
	public Vector3 Velocity;
}

internal enum ItemKind
{
	Fill, Text, Picture, Clip, Unclip
}

[StructLayout(LayoutKind.Sequential)]
internal struct NativeItem
{
	public ulong Hash;
	public ItemKind Kind;
	public int Style;
	public float X, Y, W, H, Size;
	public Color Color;
	public int Text, Length;
}

[StructLayout(LayoutKind.Sequential)]
internal unsafe struct NativeDrawList
{
	public NativeItem* Items;
	public char* Text;
	public byte* Picture;
	public int Count, TextLength, PictureWidth, PictureHeight, PictureVersion;
}

[StructLayout(LayoutKind.Sequential)]
internal struct NativeSample
{
	public double Time;
	public Vector3 Body, Left, Right;
	public Quaternion BodyRotation, Head, LeftRotation, RightRotation;
}

[StructLayout(LayoutKind.Sequential)]
internal unsafe struct NativeRemotePose
{
	public NativeSample Now, Sent;
	public Vector3 HeadOffset;
	public float ScaleFactor, Size, LerpBody, LerpFingers;
	public Vector3 HeadPosition;
	public Quaternion* Fingers;
	public int FingerCount;
}

[StructLayout(LayoutKind.Sequential)]
internal struct NativeSelfPose
{
	public Vector3 Body, Head, Left, Right;
	public Quaternion BodyRotation, HeadRotation, LeftRotation, RightRotation;
}

/// <summary>Things the Rust side asks Unity for while it works.</summary>
[StructLayout(LayoutKind.Sequential)]
internal struct NativeHost
{
	public IntPtr Ground, Blocked, Measure, Clipboard;
}

[UnmanagedFunctionPointer(CallingConvention.Winapi)]
internal unsafe delegate float GroundCallback(Vector3* from, Vector3* direction, float distance);

[UnmanagedFunctionPointer(CallingConvention.Winapi)]
internal unsafe delegate int BlockedCallback(Vector3* from, Vector3* to);

[UnmanagedFunctionPointer(CallingConvention.Winapi)]
internal unsafe delegate float MeasureCallback(char* text, int length, int style, float size);

[UnmanagedFunctionPointer(CallingConvention.Winapi)]
internal unsafe delegate int ClipboardCallback(char* buffer, int length);

/// <summary>dev_improved_core.dll, built from the core folder.</summary>
internal static unsafe class Native
{
	private const int Abi = 5;

	private const string Dll = "dev_improved_core";

	/// <summary>
	/// Windows can only load a library from a file, so the copy inside this DLL is written to a folder first.
	/// Throws if that fails or if it is from another version.
	/// </summary>
	public static void Load(string folder)
	{
		string path = Path.Combine(folder, Dll + ".dll");
		using (Stream inside = typeof(Native).Assembly.GetManifestResourceStream(Dll + ".dll") ?? throw new DllNotFoundException(Dll + " is missing from the mod"))
		{
			byte[] library = new byte[inside.Length];
			for (int read = 0; read < library.Length;)
			{
				read += inside.Read(library, read, library.Length - read);
			}
			if (!File.Exists(path) || !File.ReadAllBytes(path).AsSpan().SequenceEqual(library))
			{
				Directory.CreateDirectory(folder);
				File.WriteAllBytes(path, library);
			}
		}
		if (LoadLibraryW(path) == IntPtr.Zero)
		{
			throw new DllNotFoundException($"Could not load {path}: {new Win32Exception(Marshal.GetLastWin32Error()).Message}");
		}
		int[] sizes =
		{
			sizeof(NativePlayer), sizeof(NativeWorld), sizeof(NativeHost), sizeof(NativeCommand), sizeof(NativeOutput), sizeof(NativeStep),
			sizeof(NativeItem), sizeof(NativeDrawList), sizeof(NativeSample), sizeof(NativeRemotePose), sizeof(NativeSelfPose)
		};
		bool same = di_abi() == Abi;
		for (int i = 0; i < sizes.Length && same; i++)
		{
			same = di_size(i) == sizes[i];
		}
		if (!same)
		{
			throw new DllNotFoundException($"{path} is from a different version of the mod. Delete it and start the game again.");
		}
	}

	[DllImport("kernel32", CharSet = CharSet.Unicode, SetLastError = true)]
	private static extern IntPtr LoadLibraryW(string path);

	[DllImport(Dll)] private static extern int di_abi();
	[DllImport(Dll)] private static extern int di_size(int which);
	[DllImport(Dll)] public static extern IntPtr di_create(NativeHost* host, char* folder, int folderLength, char* rig, int rigLength);
	[DllImport(Dll)] public static extern void di_destroy(IntPtr app);
	[DllImport(Dll)] public static extern int di_update(IntPtr app, NativeWorld* world, NativeOutput* output);
	[DllImport(Dll)] public static extern int di_step(IntPtr app, NativeWorld* world, NativeStep* step);
	[DllImport(Dll)] public static extern int di_draw(IntPtr app, NativeWorld* world, NativeDrawList* list);
	[DllImport(Dll)] public static extern void di_rounded(int radius, byte* pixels);
	[DllImport(Dll)] public static extern void di_notify(IntPtr app, char* text, int length);
	[DllImport(Dll)] public static extern void di_status(IntPtr app, char* text, int length);
	[DllImport(Dll)] public static extern void di_rig_receive(IntPtr app, int rig, int owner, NativeSample* sample, double now);
	[DllImport(Dll)] public static extern int di_rig_remote(IntPtr app, int rig, NativeRemotePose* pose, int special, double now, float delta);
	[DllImport(Dll)] public static extern int di_rig_own(IntPtr app, NativeSelfPose* pose, double now, float delta, int frame);
}
