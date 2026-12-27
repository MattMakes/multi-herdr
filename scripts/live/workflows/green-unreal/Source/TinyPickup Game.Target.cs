using UnrealBuildTool;

public class TinyPickup GameTarget : TargetRules
{
	public TinyPickup GameTarget(TargetInfo Target) : base(Target)
	{
		Type = TargetType.;
		DefaultBuildSettings = BuildSettingsVersion.Latest;
		IncludeOrderVersion = EngineIncludeOrderVersion.Latest;
		ExtraModuleNames.Add("TinyPickup");
	}
}
