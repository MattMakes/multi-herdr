#include "TinyScore.h"

void UTinyScore::Add(int32 Points)
{
	Score += Points;
	OnChanged.Broadcast(Score);
}
