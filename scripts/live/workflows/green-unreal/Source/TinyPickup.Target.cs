using UnrealBuildTool;

public class TinyPickupTarget : TargetRules
{
	public TinyPickupTarget(TargetInfo Target) : base(Target)
	{
		Type = TargetType.Game;
		DefaultBuildSettings = BuildSettingsVersion.Latest;
		IncludeOrderVersion = EngineIncludeOrderVersion.Latest;
		ExtraModuleNames.Add("TinyPickup");
	}
}
