using System;
using System.Collections.Generic;
using System.IO;
using System.Reflection;
using System.Runtime.CompilerServices;
using HarmonyLib;
using UnityEngine;

namespace DevImproved;

// Keeps the mod running when the game updates. Mono only notices a missing field or method when the code
// that uses it first runs, so everything that touches the game runs through a Part, a Link or an Act:
// what the game renamed or moved is looked up again by name, and what is really gone only switches off its own feature.

/// <summary>
/// The game's types that a piece of code can't do without. Running code that mentions a missing type can crash
/// the whole game instead of throwing, so these are checked before it runs at all.
/// </summary>
internal sealed class Needs
{
	/// <summary>Without these there is nothing to build on.</summary>
	public static readonly Needs Basics = new Needs("VRRig", "GorillaTagger");
	public static readonly Needs Owner = new Needs("NetPlayer", "Photon.Realtime.Player, PhotonRealtime");
	public static readonly Needs Tagging = new Needs("GorillaGameManager", "GorillaTagManager", "NetPlayer");
	public static readonly Needs Network = new Needs("NetworkSystem", "Photon.Pun.PhotonNetwork, PhotonUnityNetworking");
	public static readonly Needs Photon = new Needs("Photon.Pun.PhotonNetwork, PhotonUnityNetworking");
	public static readonly Needs Rooms = new Needs("GorillaNetworking.PhotonNetworkController", "GorillaNetworking.GorillaComputer", "GorillaNetworking.JoinType");
	public static readonly Needs Gorilla = new Needs("GorillaLocomotion.GTPlayer");
	public static readonly Needs Mic = new Needs("Photon.Voice.Unity.Recorder, PhotonVoice");
	public static readonly Needs Clock = new Needs("BetterDayNightManager");
	public static readonly Needs Bones = new Needs("VRMap");
	public static readonly Needs Fingers = new Needs("VRMapIndex", "VRMapMiddle", "VRMapThumb");
	public static readonly Needs Jobs = new Needs("VRRigJobManager");

	public readonly string? Missing;

	private Needs(params string[] types)
	{
		Missing = Array.Find(types, type => Type.GetType(type.Contains(",") ? type : type + ", Assembly-CSharp", false) == null);
	}
}

/// <summary>One feature, as named in the menu when a game update breaks it.</summary>
internal sealed class Part
{
	public static readonly Part Camera = new Part("Camera");
	public static readonly Part Players = new Part("Player list");
	public static readonly Part Names = new Part("Player names");
	public static readonly Part Colors = new Part("Player colors");
	public static readonly Part Tags = new Part("Tag tracking");
	public static readonly Part Platform = new Part("Platform check");
	public static readonly Part Hz = new Part("Hz check");
	public static readonly Part Room = new Part("Room info");
	public static readonly Part Joining = new Part("Joining rooms");
	public static readonly Part Fly = new Part("Moving your gorilla");
	public static readonly Part Mic = new Part("Mic toggle");
	public static readonly Part Time = new Part("Time changer");
	public static readonly Part Smoothing = new Part("Player smoothing");
	public static readonly Part Board = new Part("Leaderboard");
	public static readonly Part Sounds = new Part("Menu sounds");

	/// <summary>Things nobody would miss, so they aren't worth a message.</summary>
	public static readonly Part Extras = new Part(null);

	/// <summary>Features that stopped working, in the order it happened.</summary>
	public static readonly List<string> Lost = new List<string>();

	private readonly string? _name;

	// What the game no longer supports. The part's other actions keep going.
	private readonly HashSet<Delegate> _off = new HashSet<Delegate>();

	private float _nextLog;

	private Part(string? name)
	{
		_name = name;
	}

	/// <summary>True when the game no longer has something, rather than something merely going wrong once.</summary>
	public static bool IsGone(Exception? ex)
	{
		for (; ex != null; ex = ex.InnerException)
		{
			if (ex is MissingMemberException or TypeLoadException or FileNotFoundException or FileLoadException or BadImageFormatException)
			{
				return true;
			}
		}
		return false;
	}

	public bool Run<T>(T with, Action<T> action, Needs? needs = null)
	{
		if (IsOff(action, needs))
		{
			return false;
		}
		try
		{
			action(with);
			return true;
		}
		catch (Exception ex)
		{
			Fail(ex, action);
			return false;
		}
	}

	public TResult Get<T, TResult>(T with, Func<T, TResult> read, TResult otherwise, Needs? needs = null)
	{
		if (IsOff(read, needs))
		{
			return otherwise;
		}
		try
		{
			return read(with);
		}
		catch (Exception ex)
		{
			Fail(ex, read);
			return otherwise;
		}
	}

	private bool IsOff(Delegate action, Needs? needs)
	{
		if (_off.Count > 0 && _off.Contains(action))
		{
			return true;
		}
		if (needs?.Missing == null)
		{
			return false;
		}
		_off.Add(action);
		Lose(needs.Missing + " is gone");
		return true;
	}

	private void Fail(Exception ex, Delegate action)
	{
		if (IsGone(ex))
		{
			_off.Add(action);
			Lose(ex.GetBaseException().Message);
		}
		else if (UnityEngine.Time.unscaledTime >= _nextLog)
		{
			_nextLog = UnityEngine.Time.unscaledTime + 10f;
			Log.Error($"{_name ?? "Something small"} failed: {ex}");
		}
	}

	/// <summary>Reports the feature as not (fully) working in this game version.</summary>
	public void Lose(string why)
	{
		Log.Warn($"The game changed. {_name ?? "An extra"} is affected: {why}");
		if (_name != null && !Lost.Contains(_name))
		{
			Lost.Add(_name);
		}
	}
}

/// <summary>Something the mod reads from the game. If that moved, it is found again by its name.</summary>
internal sealed class Link<TOwner, T>
{
	private readonly Part _part;

	private readonly Type _type;

	private readonly string _name;

	private readonly T _missing;

	private readonly Func<TOwner, T>? _otherwise;

	private Func<TOwner, T> _read;

	private bool _searched;

	/// <param name="direct">How to read it in the version this was built for. Null for something private.</param>
	/// <param name="missing">Used when it is gone, which counts as the feature being broken.</param>
	/// <param name="otherwise">Another way to get the same thing, so nothing breaks when it is gone.</param>
	/// <param name="type">Where to look, when it is static.</param>
	public Link(Part part, string name, Func<TOwner, T>? direct, T missing, Func<TOwner, T>? otherwise = null, Type? type = null)
	{
		_part = part;
		_name = name;
		_missing = missing;
		_otherwise = otherwise;
		_type = type ?? typeof(TOwner);
		_read = direct ?? (_ => throw new MissingFieldException(_type.Name, name));
	}

	public T Get(TOwner owner)
	{
		try
		{
			return _read(owner);
		}
		catch (Exception ex) when (!_searched && Part.IsGone(ex))
		{
			_searched = true;
		}
		_read = ByName.Reader<TOwner, T>(_type, _name) ?? _otherwise ?? Nothing();
		return _read(owner);
	}

	private Func<TOwner, T> Nothing()
	{
		_part.Lose($"{_type.Name}.{_name} is gone");
		return _ => _missing;
	}
}

/// <summary>Something the mod makes the game do, with an optional second way.</summary>
internal sealed class Act<T>
{
	private readonly Part _part;

	private readonly Action<T>? _otherwise;

	private Action<T>? _do;

	public Act(Part part, Action<T> direct, Action<T>? otherwise = null)
	{
		_part = part;
		_do = direct;
		_otherwise = otherwise;
	}

	public void Run(T with)
	{
		if (_do == null)
		{
			return;
		}
		try
		{
			_do(with);
			return;
		}
		catch (Exception ex) when (_do != _otherwise && Part.IsGone(ex))
		{
			_do = _otherwise;
			if (_otherwise == null)
			{
				_part.Lose(ex.GetBaseException().Message);
			}
		}
		_do?.Invoke(with);
	}
}

/// <summary>The game's running copy of one of its main objects.</summary>
internal sealed class Single<T> where T : MonoBehaviour
{
	private readonly Link<object?, T?> _link;

	private T? _found;

	private float _nextSearch;

	public Single(Part part, string name, Func<object?, T?> direct)
	{
		_link = new Link<object?, T?>(part, name, direct, null, _ => Search(), typeof(T));
	}

	public T? Get() => _link.Get(null);

	private T? Search()
	{
		if (_found == null && Time.unscaledTime >= _nextSearch)
		{
			_nextSearch = Time.unscaledTime + 1f;
			_found = UnityEngine.Object.FindAnyObjectByType<T>();
		}
		return _found;
	}
}

internal static class ByName
{
	private const BindingFlags All = BindingFlags.Instance | BindingFlags.Static | BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.DeclaredOnly;

	/// <summary>Reads a field, property or method without parameters, whichever has the name now.</summary>
	public static Func<TOwner, T>? Reader<TOwner, T>(Type type, string name)
	{
		// The exact name first, then other spellings such as _fps for fps.
		foreach (bool exact in new[] { true, false })
		{
			for (Type? at = type; at != null; at = at.BaseType)
			{
				foreach (MemberInfo member in at.GetMembers(All))
				{
					if ((exact ? member.Name == name : Plain(member.Name) == Plain(name)) && Reader<TOwner, T>(member) is Func<TOwner, T> reader)
					{
						if (member is not FieldInfo { IsPrivate: true } || !exact)
						{
							Log.Info($"The game changed {type.Name}.{name}. Using {at.Name}.{member.Name} instead.");
						}
						return reader;
					}
				}
			}
		}
		return null;
	}

	/// <summary>Calls a method by its name, even if it was made private or got more optional parameters.</summary>
	public static object? Call(object target, string name, params object[] with)
	{
		for (Type? at = target.GetType(); at != null; at = at.BaseType)
		{
			foreach (MethodInfo method in at.GetMethods(All))
			{
				ParameterInfo[] parameters = method.GetParameters();
				if (Plain(method.Name) != Plain(name) || method.ContainsGenericParameters || parameters.Length < with.Length)
				{
					continue;
				}
				object?[] all = new object?[parameters.Length];
				bool fits = true;
				for (int i = 0; i < all.Length && fits; i++)
				{
					fits = i < with.Length ? parameters[i].ParameterType.IsInstanceOfType(with[i]) : parameters[i].IsOptional;
					all[i] = i < with.Length ? with[i] : Type.Missing;
				}
				if (fits)
				{
					return method.Invoke(method.IsStatic ? null : target, BindingFlags.OptionalParamBinding, null, all, null);
				}
			}
		}
		throw new MissingMethodException(target.GetType().Name, name);
	}

	private static string Plain(string name)
	{
		return (name.StartsWith("m_") ? name.Substring(2) : name).TrimStart('_').ToLowerInvariant();
	}

	private static Func<TOwner, T>? Reader<TOwner, T>(MemberInfo member)
	{
		switch (member)
		{
		case FieldInfo field when Fits<T>(field.FieldType):
			if (!field.IsStatic && field.FieldType == typeof(T) && field.DeclaringType!.IsAssignableFrom(typeof(TOwner)) && !typeof(TOwner).IsValueType)
			{
				// Fast and without garbage. Reading Hz always comes this way.
				try
				{
					AccessTools.FieldRef<object, T> fast = AccessTools.FieldRefAccess<T>(field.DeclaringType, field.Name);
					return owner => fast(owner!);
				}
				catch (Exception)
				{
					// The slow way below works everywhere.
				}
			}
			return owner => Convert<T>(field.GetValue(field.IsStatic ? null : owner));
		case PropertyInfo property when property.GetMethod != null && property.GetIndexParameters().Length == 0 && Fits<T>(property.PropertyType):
			return owner => Convert<T>(property.GetValue(property.GetMethod.IsStatic ? null : owner));
		case MethodInfo method when !method.ContainsGenericParameters && method.GetParameters().Length == 0 && Fits<T>(method.ReturnType):
			return owner => Convert<T>(method.Invoke(method.IsStatic ? null : owner, null));
		default:
			return null;
		}
	}

	private static bool Fits<T>(Type type)
	{
		return typeof(T).IsAssignableFrom(type) || IsNumber(type) && IsNumber(typeof(T));
	}

	private static bool IsNumber(Type type)
	{
		return type.IsEnum || type.IsPrimitive && type != typeof(bool) && type != typeof(char) && type != typeof(IntPtr) && type != typeof(UIntPtr);
	}

	private static T Convert<T>(object? value)
	{
		return value is T fits ? fits : value == null ? default! : (T)System.Convert.ChangeType(value, typeof(T));
	}

	/// <summary>Everything this DLL was built against that the running game doesn't have.</summary>
	public static List<string> FindMissing(out int count)
	{
		List<string> missing = new List<string>();
		Module module = typeof(ByName).Module;
		count = 0;
		// Token 0x0A000001 is the first field or method used from another DLL. They end where the token is out of range.
		for (int token = 0x0A000001; token < 0x0A010000; token++, count++)
		{
			try
			{
				module.ResolveMember(token);
			}
			catch (ArgumentOutOfRangeException)
			{
				break;
			}
			catch (Exception ex) when (Part.IsGone(ex))
			{
				missing.Add(ex.GetBaseException().Message);
			}
			catch (Exception)
			{
				// Members of generic types can't be looked up on their own.
			}
		}
		return new List<string>(new HashSet<string>(missing));
	}
}
