using UnrealBuildTool;

public class TinyPickupEditor EditorTarget : TargetRules
{
	public TinyPickupEditor EditorTarget(TargetInfo Target) : base(Target)
	{
		Type = TargetType.;
		DefaultBuildSettings = BuildSettingsVersion.Latest;
		IncludeOrderVersion = EngineIncludeOrderVersion.Latest;
		ExtraModuleNames.Add("TinyPickup");
	}
}
