using System.Collections.Generic;
using UnityEngine;
using UnityEngine.UI;

namespace DevImproved;

/// <summary>The original leaderboard canvas. The core decides what it says; nothing on it is moved.</summary>
internal sealed class Board
{
	// The order of app.rs' Slot. The last one is the watched player's colour.
	private static readonly string[] Slots =
	{
		"Text (1)", "TeamName1", "TeamName2", "TeamPoints1", "TeamPoints2", "CurrentTime", "CurrentTime (1)",
		"board1", "board2", "Scoreheader (1)", "Scoreheader"
	};

	private static readonly string[] Unused = { "RawImage (1)", "VersionTex", "VersionTex (2)", "VersionTex (1)", "RawImage (3)", "RawImage (2)" };

	private readonly Canvas _canvas;

	private readonly Text[] _texts;

	private readonly RawImage _color;

	public Font Font { get; }

	public Board(GameObject canvas)
	{
		Object.DontDestroyOnLoad(canvas);
		_canvas = canvas.GetComponent<Canvas>();
		_texts = System.Array.ConvertAll(Slots, slot => canvas.transform.Find(slot).GetComponent<Text>());
		_color = canvas.transform.Find("RawImage").GetComponent<RawImage>();
		Font = _texts[7].font;
		HashSet<string> unused = new HashSet<string>(Unused);
		foreach (Transform child in canvas.GetComponentsInChildren<Transform>(includeInactive: true))
		{
			if (child != canvas.transform && unused.Remove(child.name))
			{
				Object.Destroy(child.gameObject);
			}
		}
		foreach (Text list in new[] { _texts[7], _texts[8] })
		{
			list.fontStyle = FontStyle.BoldAndItalic;
			list.alignment = TextAnchor.UpperLeft;
			list.horizontalOverflow = HorizontalWrapMode.Overflow;
			list.verticalOverflow = VerticalWrapMode.Overflow;
			list.lineSpacing = 0.92f;
			list.supportRichText = true;
		}
		_texts[0].supportRichText = true;
		_texts[10].supportRichText = true;
		foreach (Text text in canvas.GetComponentsInChildren<Text>(includeInactive: true))
		{
			// In the text's own units; every text here has a font size of 300.
			Shadow shadow = text.gameObject.AddComponent<Shadow>();
			shadow.effectColor = new Color(0f, 0f, 0f, 0.8f);
			shadow.effectDistance = new Vector2(16f, -16f);
		}
		foreach (Image panel in canvas.GetComponentsInChildren<Image>(includeInactive: true))
		{
			// The see-through black panels; the solid strip stays as it is.
			if (panel.color.a < 0.5f)
			{
				panel.color = new Color(1f, 1f, 1f, 0.45f);
			}
		}
		_canvas.enabled = false;
	}

	public void SetFont(Font font)
	{
		foreach (Text text in _canvas.GetComponentsInChildren<Text>(includeInactive: true))
		{
			text.font = font;
		}
	}

	public void Show(bool on)
	{
		if (_canvas.enabled != on)
		{
			_canvas.enabled = on;
		}
	}

	public void SetText(int slot, string text)
	{
		_texts[slot].text = text;
	}

	public void SetColor(int slot, Color color)
	{
		if (slot < _texts.Length)
		{
			_texts[slot].color = color;
		}
		else
		{
			_color.color = color;
		}
	}
}
