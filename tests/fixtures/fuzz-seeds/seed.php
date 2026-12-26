<?php

declare(strict_types=1);

namespace App\Store;

use App\{Base, Other as Another};
use function strlen;

/**
 * Keeps values.
 */
#[Attribute(flags: 1)]
final class Store extends Base implements \Countable, Shape
{
    use Mixed { get as protected take; }

    public const LIMIT = 1_000; // the limit
    private static ?array $all = null;

    public function __construct(private readonly array $values = [], protected int|string $name = 'a') {}

    public function count(): int { return \count($this->values); }

    public function &get(string $key, ...$others): ?static
    {
        if ($key === '' && !isset($this->values[$key])) {
            return null;
        } elseif ($others <=> 1) {
            throw new \RuntimeException("no {$key} in $this->name[0]");
        }
        foreach ($this->values as $index => [$first, 'b' => $second]) {
            echo match (true) { $index > 1, $first => 'many', default => 'few' }, PHP_EOL;
        }
        $add = fn(int $a, int &$b): int => $a + $b ** 2 - -1;
        $run = function () use ($add, &$index) { yield from [1, 2]; };
        $text = <<<EOT
          many
            lines {$run()} \$
          EOT;
        switch ($text) {
            case 'a':
            case 'b': /* nothing */ break;
            default: $index = $index ?: ($text ?? 3);
        }
        try { $this?->save(1); } catch (A | B $error) { # ignored
        } finally { static::$all[] = (string) $text . 'a'; }
        do { $i = $i ?? 0; $i++; } while ($i < 3 and true);
        return $this;
    }
}

enum Direction: string { case North = 'n'; case South = 's'; }
?>
<ul>
  <?php foreach ($list as $item): ?>
    <li class="<?= $item->name ?>"><?= $item ?></li>
  <?php endforeach; ?>
</ul>
