#pragma once

#include "Blueprint/UserWidget.h"
#include "CoreMinimal.h"
#include "TinyScoreWidget.generated.h"

class UTextBlock;

UCLASS()
class TINYPICKUP_API UTinyScoreWidget : public UUserWidget
{
	GENERATED_BODY()

protected:
	virtual void NativeOnInitialized() override;

private:
	void Show(int32 Score);

	UPROPERTY()
	TObjectPtr<UTextBlock> Text;
};
