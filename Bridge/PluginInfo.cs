using BepInEx.Logging;

namespace DevImproved;

internal static class PluginInfo
{
	public const string Guid = "com.dev9998.gtc.devcameramod";
	public const string Name = "DevCameraMod [Improved] - Made By Ollie";
	public const string Version = "2.3.0";
}

internal static class Log
{
	private static readonly ManualLogSource Source = Logger.CreateLogSource("DevImproved");

	internal static void Info(string message) => Source.LogInfo(message);
	internal static void Warn(string message) => Source.LogWarning(message);
	internal static void Error(string message) => Source.LogError(message);
}
