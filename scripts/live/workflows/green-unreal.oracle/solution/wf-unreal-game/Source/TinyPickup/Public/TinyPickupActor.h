#pragma once

#include "CoreMinimal.h"
#include "GameFramework/Actor.h"
#include "TinyPickupActor.generated.h"

UCLASS()
class TINYPICKUP_API ATinyPickup : public AActor
{
	GENERATED_BODY()

public:
	ATinyPickup();

	virtual void NotifyActorBeginOverlap(AActor* OtherActor) override;

	UPROPERTY(EditAnywhere, Category = "Pickup", meta = (ClampMin = 1))
	int32 Value = 1;
};
