#include "TinyScoreWidget.h"

#include "Blueprint/WidgetTree.h"
#include "Components/TextBlock.h"
#include "Engine/World.h"
#include "TinyScore.h"

void UTinyScoreWidget::NativeOnInitialized()
{
	Super::NativeOnInitialized();
	Text = WidgetTree->ConstructWidget<UTextBlock>();
	WidgetTree->RootWidget = Text;
	UTinyScore* Score = GetWorld()->GetSubsystem<UTinyScore>();
	Score->OnChanged.AddUObject(this, &UTinyScoreWidget::Show);
	Show(Score->Get());
}

void UTinyScoreWidget::Show(int32 Score)
{
	Text->SetText(FText::AsNumber(Score));
}
