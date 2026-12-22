# PHP: the project's oldest PHP version decides the syntax

mago 1.66.3 formats for the newest PHP version unless a mago config names another one. In a project that supports PHP 8.1, as this `composer.json` says, it writes code that PHP 8.1 refuses:

```json
{ "require": { "php": "^8.1" } }
```

```php
// input
$a = (new Foo())->bar();

// mago fmt
$a = new Foo()->bar();

// rasp fmt
$a = (new Foo())->bar();
```

The same goes for the comma after the last parameter of a function, which PHP 7.4 refuses.

When the project has no mago config, rasp gives mago the oldest version that `require.php` in the nearest `composer.json` allows, and PHP 7.4 when nothing names a version. `rasp lint` passes the version of `composer.json` too, so it does not ask for functions that PHP version does not have. With a mago config or `MAGO_PHP_VERSION`, rasp prints what mago prints.
