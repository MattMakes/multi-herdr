#include "Engine/Engine.h"
#include "Engine/World.h"
#include "GameFramework/Pawn.h"
#include "Misc/AutomationTest.h"
#include "TinyPickupActor.h"
#include "TinyScore.h"

#if WITH_DEV_AUTOMATION_TESTS

IMPLEMENT_SIMPLE_AUTOMATION_TEST(FTinyPickupAddsScoreTest, "TinyPickup.Pickup.AddsScore",
	EAutomationTestFlags::EditorContext | EAutomationTestFlags::ProductFilter)

bool FTinyPickupAddsScoreTest::RunTest(const FString& Parameters)
{
	UWorld* World = UWorld::CreateWorld(EWorldType::Game, false);
	GEngine->CreateNewWorldContext(EWorldType::Game).SetCurrentWorld(World);
	ATinyPickup* Pickup = World->SpawnActor<ATinyPickup>();
	APawn* Pawn = World->SpawnActor<APawn>();
	Pickup->Value = 5;
	Pickup->NotifyActorBeginOverlap(Pawn);
	TestEqual(TEXT("score after the pickup"), World->GetSubsystem<UTinyScore>()->Get(), 5);
	TestTrue(TEXT("the pickup is gone"), Pickup->IsActorBeingDestroyed());
	GEngine->DestroyWorldContext(World);
	World->DestroyWorld(false);
	return true;
}

#endif
