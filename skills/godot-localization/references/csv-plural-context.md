> ← Back to [SKILL.md](../SKILL.md)

# CSV Plural and Context Support (Godot 4.6+)

Godot 4.6 extends the CSV translation format with features that were PO-only before. Source: the Godot manual, "Localization using spreadsheets".

## New CSV columns and row

| Header | Kind | Purpose |
|--------|------|---------|
| `?context` | column | Disambiguates rows with the same key but different meanings (e.g. "Letter" of the alphabet vs. "Letter" as mail) |
| `?plural` | column | The source plural of the key: the second argument of `tr_n()` (the PO `msgid_plural`) |
| `?pluralrule` | row | A row whose first cell is `?pluralrule`. Each locale cell holds a gettext plural rule such as `nplurals=2; plural=(n >= 2);`. Leave a cell empty to use the built-in rule of that locale |

Put `?plural` and `?context` in any column except the first, which holds the keys. By convention `?plural` is the second column and `?context` follows it.

## Plural forms

The row of a key holds plural form 0 of each locale. Each following row with an empty key cell holds the next form (1, 2, ...). A locale with 3 forms fills 3 rows; a locale with 1 form, such as Japanese, fills only the first.

```csv
keys,?plural,en,fr,ru,ja
?pluralrule,,,nplurals=2; plural=(n >= 2);,,
ENEMY_COUNT,ENEMY_COUNT_PLURAL,%d enemy,%d ennemi,%d враг,敵%d体
,,%d enemies,%d ennemis,%d врага,
,,,,%d врагов,
```

```gdscript
var enemy_count := 3
var msg: String = tr_n("ENEMY_COUNT", "ENEMY_COUNT_PLURAL", enemy_count) % enemy_count
```

```csharp
int enemyCount = 3;
string msg = TrN("ENEMY_COUNT", "ENEMY_COUNT_PLURAL", enemyCount).Replace("%d", enemyCount.ToString());
```

`tr_n()` looks up only its first argument. Godot returns the second argument only when no loaded translation has the key and the count is not 1. With English-as-key, put the English plural text in `?plural` and pass the same text as the second argument, as the Godot manual does: `tr_n("There is %d apple", "There are %d apples", n)`.

## Context

```csv
keys,?context,en,cs,de
ITEM_FILE,noun,File,Soubor,Datei
ITEM_FILE,verb,File,Uložit,Ablegen
```

```gdscript
var file_noun: String = tr("ITEM_FILE", "noun")
var file_verb: String = tr("ITEM_FILE", "verb")
```

```csharp
string fileNoun = Tr("ITEM_FILE", "noun");
string fileVerb = Tr("ITEM_FILE", "verb");
```

`tr_n()` takes the context as its 4th argument: `tr_n("ENEMY_COUNT", "ENEMY_COUNT_PLURAL", n, "hud")`.

## Limits

- Rows with a context or plural forms do not auto-translate on a `Control`. Set the text from code with `tr()` or `tr_n()`.
- Before Godot 4.6 the importer has no `?plural` or `?context`: use PO files with `msgid_plural`, `msgstr[n]` and `msgctxt`.
