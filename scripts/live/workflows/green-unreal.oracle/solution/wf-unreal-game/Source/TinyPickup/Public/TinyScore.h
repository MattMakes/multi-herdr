#pragma once

#include "CoreMinimal.h"
#include "Subsystems/WorldSubsystem.h"
#include "TinyScore.generated.h"

DECLARE_MULTICAST_DELEGATE_OneParam(FTinyScoreChanged, int32);

UCLASS()
class TINYPICKUP_API UTinyScore : public UWorldSubsystem
{
	GENERATED_BODY()

public:
	void Add(int32 Points);
	int32 Get() const { return Score; }

	FTinyScoreChanged OnChanged;

private:
	int32 Score = 0;
};
