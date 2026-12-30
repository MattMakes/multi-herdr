using UnrealBuildTool;

public class TinyPickupEditorTarget : TargetRules
{
	public TinyPickupEditorTarget(TargetInfo Target) : base(Target)
	{
		Type = TargetType.Editor;
		DefaultBuildSettings = BuildSettingsVersion.Latest;
		IncludeOrderVersion = EngineIncludeOrderVersion.Latest;
		ExtraModuleNames.Add("TinyPickup");
	}
}
