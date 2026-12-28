<?php
declare(strict_types=1);
/** Doc @param int $a */
namespace App\Models;
use Foo\{Bar, Baz as Qux}; use function strlen;
#[Attribute(Attribute::TARGET_CLASS)]
final readonly class User extends Model implements \Countable, JsonSerializable {
    use HasName, HasAge { HasName::name insteadof HasAge; HasAge::name as protected ageName; }
    public const string A = 'a', B = "b\n";
    public function __construct(private readonly ?int $id = null, protected string|int $name = 'x',) { parent::__construct(); }
    abstract protected static function make(array &$list, int ...$rest): ?static;
    public function count(): int { // tail
        return match (true) { $this->a, $this->b => 1, default => throw new \Exception("x {$this->name[0]} ${y}"), };
    }
}
enum Suit: string { case Hearts = 'H'; case Spades = 'S'; const X = self::Hearts; }
function f(int $a, callable $b = null): iterable { yield $a => $b; yield from [1, 2]; }
if ($a && !$b || $c <=> $d): echo 1, 2; elseif ($x): ?>
<p class="<?= $cls ?>">Text</p>
<?php else: foreach ($list as $k => [$x, 'y' => $y]) { continue 2; } endif;
$f = fn(int $x): int => $x ** 2 + -$y % 3; $g = function () use (&$f): void {};
$s = <<<EOT
  Hello $name {$a->b['c']}
  EOT;
$n = <<<'RAW'
raw $text
RAW;
$arr = ['a' => 1, 'b' => [1, 2, 3], ...$rest]; $x ??= $a?->b()?->c ?? 'd' . "e" . 1.50;
try { $o = new class(1) extends A {}; } catch (A | B $e) { } finally { unset($a, $b); }
switch ($a) { case 1: case 2: break; default: return; }
for ($i = 0, $j = 1; $i < 10; $i++, --$j); while (true) { goto end; } do { $a = (int) $b; } while ($a);
end: echo `ls`; # hash comment
static fn&(array $x) => $x; print("a") and exit(1);
