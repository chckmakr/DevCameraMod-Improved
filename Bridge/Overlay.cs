using System;
using System.Collections.Generic;
using System.IO;
using UnityEngine;

namespace DevImproved;

/// <summary>Draws the core's finished list of shapes and text: the menu, name tags and notices.</summary>
internal sealed unsafe class Overlay
{
	private const int Bold = 16;

	private static readonly TextAnchor[] Sides = { TextAnchor.MiddleLeft, TextAnchor.MiddleCenter, TextAnchor.MiddleRight };

	private readonly Dictionary<int, GUIStyle> _rounded = new Dictionary<int, GUIStyle>();

	private readonly Dictionary<(int style, int size), GUIStyle> _styles = new Dictionary<(int, int), GUIStyle>();

	private readonly Dictionary<ulong, GUIContent> _texts = new Dictionary<ulong, GUIContent>();

	private readonly GUIContent _measured = new GUIContent();

	/// <summary>By the core's numbers: the menu's, the leaderboard's, the game's own and Census.</summary>
	private readonly Font?[] _fonts = new Font?[4];

	private NativeDrawList _list;

	private Texture2D? _picture;

	private int _pictureVersion;

	private float _nextFontSearch;

	public int Frame { get; private set; } = -1;

	public Overlay(string folder, Board? board)
	{
		// A font file next to the mod replaces the menu's and the leaderboard's font.
		string? custom = FindFont(folder, census: false);
		if (custom != null)
		{
			_fonts[0] = new Font(custom);
			board?.SetFont(_fonts[0]!);
			Log.Info("Using the font " + Path.GetFileName(custom));
		}
		else
		{
			_fonts[0] = Font.CreateDynamicFontFromOSFont("Segoe UI", 16);
		}
		_fonts[1] = board?.Font;
		string?[] places =
		{
			folder,
			Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "Microsoft", "Windows", "Fonts"),
			Environment.GetFolderPath(Environment.SpecialFolder.Fonts)
		};
		foreach (string? place in places)
		{
			string? census = FindFont(place, census: true);
			if (census != null)
			{
				_fonts[3] = new Font(census);
				return;
			}
		}
		Log.Warn("Census font not found. Put its .ttf next to DevImproved.dll.");
	}

	private static string? FindFont(string? folder, bool census)
	{
		if (string.IsNullOrEmpty(folder) || !Directory.Exists(folder))
		{
			return null;
		}
		foreach (string file in Directory.GetFiles(folder, census ? "*census*" : "*"))
		{
			bool font = file.EndsWith(".ttf", StringComparison.OrdinalIgnoreCase) || file.EndsWith(".otf", StringComparison.OrdinalIgnoreCase);
			if (font && Path.GetFileName(file).IndexOf("census", StringComparison.OrdinalIgnoreCase) >= 0 == census)
			{
				return file;
			}
		}
		return null;
	}

	/// <summary>One bit for each font that can be used.</summary>
	public int FontsReady()
	{
		// The game loads the font it draws player names with along with its main scene.
		if (_fonts[2] == null && Time.unscaledTime >= _nextFontSearch)
		{
			_nextFontSearch = Time.unscaledTime + 5f;
			_fonts[2] = Array.Find(Resources.FindObjectsOfTypeAll<Font>(), font => font.name == "UtopiumPixel");
		}
		int ready = 0;
		for (int i = 0; i < _fonts.Length; i++)
		{
			ready |= _fonts[i] != null ? 1 << i : 0;
		}
		return ready;
	}

	public float Measure(char* text, int length, int style, float size)
	{
		try
		{
			_measured.text = new string(text, 0, length);
			return Style(style, Mathf.RoundToInt(size)).CalcSize(_measured).x;
		}
		catch
		{
			return length * size * 0.5f;
		}
	}

	public void Take(NativeDrawList list)
	{
		_list = list;
		Frame = Time.frameCount;
		if (list.PictureVersion == _pictureVersion || list.PictureWidth <= 0 || list.PictureHeight <= 0)
		{
			return;
		}
		_pictureVersion = list.PictureVersion;
		if (_picture == null || _picture.width != list.PictureWidth || _picture.height != list.PictureHeight)
		{
			if (_picture != null)
			{
				UnityEngine.Object.Destroy(_picture);
			}
			_picture = new Texture2D(list.PictureWidth, list.PictureHeight, TextureFormat.RGBA32, mipChain: false)
			{
				hideFlags = HideFlags.HideAndDontSave,
				wrapMode = TextureWrapMode.Clamp
			};
		}
		_picture.LoadRawTextureData((IntPtr)list.Picture, list.PictureWidth * list.PictureHeight * 4);
		_picture.Apply(updateMipmaps: false);
	}

	public void Draw()
	{
		Color color = GUI.color;
		Color content = GUI.contentColor;
		Vector2 origin = Vector2.zero;
		int clips = 0;
		for (int i = 0; i < _list.Count; i++)
		{
			ref NativeItem item = ref _list.Items[i];
			Rect rect = new Rect(Mathf.Round(item.X) - origin.x, Mathf.Round(item.Y) - origin.y, Mathf.Round(item.W), Mathf.Round(item.H));
			switch (item.Kind)
			{
			case ItemKind.Fill:
				GUI.color = item.Color;
				int radius = Mathf.Min(Mathf.RoundToInt(item.Size), Mathf.FloorToInt(Mathf.Min(rect.width, rect.height) / 2f));
				if (radius <= 0)
				{
					GUI.DrawTexture(rect, Texture2D.whiteTexture);
				}
				else
				{
					Rounded(radius).Draw(rect, false, false, false, false);
				}
				break;
			case ItemKind.Text:
				GUI.color = Color.white;
				GUI.contentColor = item.Color;
				Style(item.Style, Mathf.RoundToInt(item.Size)).Draw(rect, Content(ref item), false, false, false, false);
				break;
			case ItemKind.Picture when _picture != null:
				GUI.color = item.Color;
				GUI.DrawTexture(rect, _picture);
				break;
			case ItemKind.Clip:
				GUI.BeginClip(rect);
				origin += rect.position;
				clips++;
				break;
			case ItemKind.Unclip when clips > 0:
				GUI.EndClip();
				origin = Vector2.zero;
				clips--;
				break;
			}
		}
		for (; clips > 0; clips--)
		{
			GUI.EndClip();
		}
		GUI.color = color;
		GUI.contentColor = content;
	}

	public void Release()
	{
		foreach (GUIStyle style in _rounded.Values)
		{
			UnityEngine.Object.Destroy(style.normal.background);
		}
		_rounded.Clear();
		if (_picture != null)
		{
			UnityEngine.Object.Destroy(_picture);
		}
	}

	private GUIContent Content(ref NativeItem item)
	{
		if (!_texts.TryGetValue(item.Hash, out GUIContent content))
		{
			if (_texts.Count > 2000)
			{
				_texts.Clear();
			}
			_texts[item.Hash] = content = new GUIContent(new string(_list.Text, item.Text, item.Length));
		}
		return content;
	}

	private GUIStyle Style(int style, int size)
	{
		if (_styles.TryGetValue((style, size), out GUIStyle found) && found.font != null)
		{
			return found;
		}
		if (_styles.Count > 400)
		{
			_styles.Clear();
		}
		Font? font = _fonts[style & 3];
		GUIStyle made = new GUIStyle
		{
			fontSize = Mathf.Max(6, size),
			fontStyle = (style & Bold) != 0 ? FontStyle.Bold : FontStyle.Normal,
			alignment = Sides[Mathf.Clamp(style >> 5, 0, 2)],
			clipping = TextClipping.Overflow,
			richText = false,
			wordWrap = false,
			font = font != null ? font : GUI.skin.font
		};
		// White here; GUI.contentColor supplies the real colour.
		made.normal.textColor = Color.white;
		return _styles[(style, size)] = made;
	}

	private GUIStyle Rounded(int radius)
	{
		if (_rounded.TryGetValue(radius, out GUIStyle style))
		{
			return style;
		}
		int size = radius * 2 + 2;
		byte[] pixels = new byte[size * size * 4];
		fixed (byte* pointer = pixels)
		{
			Native.di_rounded(radius, pointer);
		}
		Texture2D texture = new Texture2D(size, size, TextureFormat.RGBA32, mipChain: false)
		{
			hideFlags = HideFlags.HideAndDontSave,
			wrapMode = TextureWrapMode.Clamp
		};
		texture.LoadRawTextureData(pixels);
		texture.Apply(updateMipmaps: false);
		style = new GUIStyle { border = new RectOffset(radius, radius, radius, radius) };
		style.normal.background = texture;
		return _rounded[radius] = style;
	}
}
