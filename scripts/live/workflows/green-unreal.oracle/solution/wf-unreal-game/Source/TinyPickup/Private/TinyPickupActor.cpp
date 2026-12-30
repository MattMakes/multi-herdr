#include "TinyPickupActor.h"

#include "Components/SphereComponent.h"
#include "Engine/World.h"
#include "GameFramework/Pawn.h"
#include "TinyScore.h"

ATinyPickup::ATinyPickup()
{
	USphereComponent* Sphere = CreateDefaultSubobject<USphereComponent>(TEXT("Sphere"));
	Sphere->InitSphereRadius(50.0f);
	Sphere->SetCollisionProfileName(TEXT("OverlapAllDynamic"));
	SetRootComponent(Sphere);
}

void ATinyPickup::NotifyActorBeginOverlap(AActor* OtherActor)
{
	Super::NotifyActorBeginOverlap(OtherActor);
	if (IsActorBeingDestroyed() || !Cast<APawn>(OtherActor))
	{
		return;
	}
	GetWorld()->GetSubsystem<UTinyScore>()->Add(Value);
	Destroy();
}
