<?php

declare(strict_types=1);

require __DIR__ . '/vendor/autoload.php';

use AshAllenDesign\ShortURL\Classes\Builder;
use AshAllenDesign\ShortURL\Classes\KeyGenerator;
use AshAllenDesign\ShortURL\Classes\Resolver;
use AshAllenDesign\ShortURL\Classes\UserAgent\ParserPhpDriver;
use AshAllenDesign\ShortURL\Classes\Validation;
use AshAllenDesign\ShortURL\Controllers\ShortURLController;
use AshAllenDesign\ShortURL\Events\ShortURLVisited;
use AshAllenDesign\ShortURL\Exceptions\ShortURLException;
use AshAllenDesign\ShortURL\Exceptions\ValidationException;
use AshAllenDesign\ShortURL\Models\ShortURL;
use AshAllenDesign\ShortURL\Models\ShortURLVisit;
use AshAllenDesign\ShortURL\Providers\ShortURLProvider;
use Carbon\Carbon;
use Hashids\Hashids;
use Illuminate\Config\Repository as ConfigRepository;
use Illuminate\Container\Container;
use Illuminate\Database\Capsule\Manager as Capsule;
use Illuminate\Database\DatabaseManager;
use Illuminate\Database\Eloquent\Model;
use Illuminate\Events\Dispatcher;
use Illuminate\Filesystem\Filesystem;
use Illuminate\Foundation\Application;
use Illuminate\Http\Request;
use Illuminate\Routing\Redirector;
use Illuminate\Routing\Router;
use Illuminate\Routing\UrlGenerator;
use Illuminate\Support\Arr;
use Illuminate\Support\Facades\Event;
use Illuminate\Support\Facades\Facade;
use Illuminate\Support\Facades\Schema;
use Illuminate\Translation\ArrayLoader;
use Illuminate\Translation\Translator;
use Illuminate\Validation\Factory as ValidatorFactory;
use Symfony\Component\HttpKernel\Exception\HttpExceptionInterface;

date_default_timezone_set('UTC');

$rootDir = dirname(__DIR__, 2);
$casesDir = $rootDir . '/conformance/cases';
$fixturesDir = $rootDir . '/conformance/fixtures';

if (!is_dir($fixturesDir)) {
    mkdir($fixturesDir, 0777, true);
}

/**
 * Boot a minimal, deterministic Laravel container + SQLite in-memory database
 * with ashallendesign/short-url's real config, migrations, models, and services.
 */
function bootApp(array $configOverrides = []): Application
{
    $baseConfig = require __DIR__ . '/vendor/ashallendesign/short-url/config/short-url.php';

    $app = new Application(__DIR__);
    Container::setInstance($app);
    Facade::clearResolvedInstances();
    Facade::setFacadeApplication($app);

    $config = new ConfigRepository([
        'app' => [
            'name' => 'short-url-conformance',
            'env' => 'testing',
            'debug' => true,
            'url' => 'https://app.example.test',
            'timezone' => 'UTC',
            'locale' => 'en',
            'fallback_locale' => 'en',
        ],
        'database' => [
            'default' => 'sqlite',
            'connections' => [
                'sqlite' => [
                    'driver' => 'sqlite',
                    'database' => ':memory:',
                    'prefix' => '',
                    'foreign_key_constraints' => true,
                ],
                'default' => [
                    'driver' => 'sqlite',
                    'database' => ':memory:',
                    'prefix' => '',
                    'foreign_key_constraints' => true,
                ],
            ],
        ],
        'short-url' => $baseConfig,
    ]);

    foreach ($configOverrides as $key => $value) {
        $config->set($key, $value);
    }

    $app->instance('config', $config);
    $app->instance('files', new Filesystem());

    $events = new Dispatcher($app);
    $app->instance('events', $events);

    $translator = new Translator(new ArrayLoader(), 'en');
    // Load Illuminate's English validation messages for laravel-config-validator.
    $langPath = __DIR__ . '/vendor/laravel/framework/src/Illuminate/Translation/lang/en/validation.php';
    if (file_exists($langPath)) {
        $translator->addLines(
            array_combine(
                array_map(static fn (string $k): string => 'validation.' . $k, array_keys(require $langPath)),
                array_values(require $langPath)
            ),
            'en'
        );
    }
    $app->instance('translator', $translator);
    $app->instance('validator', new ValidatorFactory($translator, $app));

    $capsule = new Capsule($app);
    $capsule->addConnection($config->get('database.connections.sqlite'), 'default');
    $capsule->addConnection($config->get('database.connections.sqlite'), 'sqlite');
    $capsule->getDatabaseManager()->setDefaultConnection('sqlite');
    $capsule->setEventDispatcher($events);
    $capsule->setAsGlobal();
    $capsule->bootEloquent();
    $app->instance('db', $capsule->getDatabaseManager());
    $app->instance('db.schema', $capsule->getDatabaseManager()->connection('sqlite')->getSchemaBuilder());

    $router = new Router($events, $app);
    $app->instance('router', $router);

    $request = Request::create($config->get('app.url', 'https://app.example.test'), 'GET');
    $app->instance('request', $request);

    $urlGenerator = new UrlGenerator($router->getRoutes(), $request);
    $app->instance('url', $urlGenerator);
    $app->instance('redirect', new Redirector($urlGenerator));

    $provider = new ShortURLProvider($app);
    $provider->register();

    // Run the 6 real upstream migrations.
    $migrationsDir = __DIR__ . '/vendor/ashallendesign/short-url/database/migrations';
    $migrationFiles = glob($migrationsDir . '/*.php');
    sort($migrationFiles);
    foreach ($migrationFiles as $migrationFile) {
        $migration = require $migrationFile;
        $migration->up();
    }

    return $app;
}

function readJson(string $path): array
{
    return json_decode(file_get_contents($path), true, 512, JSON_THROW_ON_ERROR);
}

function writeJson(string $path, array $data): void
{
    $json = json_encode(
        $data,
        JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE | JSON_THROW_ON_ERROR
    );
    file_put_contents($path, $json . "\n");
}

function normalizeConfigValue(mixed $value): mixed
{
    if (is_array($value)) {
        if (array_is_list($value)) {
            return array_map(normalizeConfigValue(...), $value);
        }
        ksort($value);
        $out = [];
        foreach ($value as $k => $v) {
            $out[$k] = normalizeConfigValue($v);
        }
        return $out;
    }
    return $value;
}

function formatUtc(?Carbon $dt): ?string
{
    return $dt?->copy()->setTimezone('UTC')->format('Y-m-d\TH:i:s\Z');
}

// ---------------------------------------------------------------------------
// 1. config-defaults.json
// ---------------------------------------------------------------------------
$configCases = readJson($casesDir . '/config-defaults.json');
$rawConfig = require __DIR__ . '/vendor/ashallendesign/short-url/config/short-url.php';
$configFixtures = [];
foreach ($configCases['cases'] as $case) {
    $value = Arr::get($rawConfig, $case['key']);
    $configFixtures[] = [
        'id' => $case['id'],
        'key' => $case['key'],
        'expected' => normalizeConfigValue($value),
    ];
}
writeJson($fixturesDir . '/config-defaults.json', [
    'cases' => $configFixtures,
]);

// ---------------------------------------------------------------------------
// 2. config-validation.json
// ---------------------------------------------------------------------------
$validationCases = readJson($casesDir . '/config-validation.json');
$validationFixtures = [];
foreach ($validationCases['cases'] as $case) {
    $overrides = [];
    foreach ($case['overrides'] as $k => $v) {
        $overrides['short-url.' . $k] = $v;
    }
    $app = bootApp($overrides);
    $validation = new Validation();
    $valid = false;
    $error = null;
    try {
        $valid = $validation->validateConfig();
    } catch (ValidationException $e) {
        $valid = false;
        $error = $e->getMessage();
    }
    $validationFixtures[] = [
        'id' => $case['id'],
        'overrides' => $case['overrides'] === [] ? (object) [] : $case['overrides'],
        'valid' => $valid,
        'error' => $error,
    ];
}
writeJson($fixturesDir . '/config-validation.json', [
    'cases' => $validationFixtures,
]);

// ---------------------------------------------------------------------------
// 3. builder.json
// ---------------------------------------------------------------------------
$builderCases = readJson($casesDir . '/builder.json');
$frozenNow = Carbon::parse($builderCases['frozen_now'], 'UTC');
Carbon::setTestNow($frozenNow);

$prefixFixtures = [];
foreach ($builderCases['prefix_cases'] as $case) {
    $app = bootApp([
        'short-url.prefix' => $case['prefix'],
        'short-url.default_url' => $builderCases['default_url'],
        'app.url' => $builderCases['app_url'],
    ]);
    /** @var Builder $builder */
    $builder = $app->make('short-url.builder');
    $prefixFixtures[] = [
        'id' => $case['id'],
        'input' => $case['prefix'],
        'expected' => $builder->prefix(),
    ];
}

$hashidsSeedFixtures = [];
foreach ($builderCases['hashids_seed_cases'] as $case) {
    $hashids = new Hashids(
        salt: $case['salt'],
        minHashLength: $case['key_length'],
        alphabet: $case['alphabet']
    );
    $keyGen = new KeyGenerator($hashids);
    $hashidsSeedFixtures[] = [
        'id' => $case['id'],
        'seed' => $case['seed'],
        'salt' => $case['salt'],
        'key_length' => $case['key_length'],
        'alphabet' => $case['alphabet'],
        'expected_key' => $keyGen->generateKeyUsing($case['seed']),
    ];
}

$builderFixtures = [];
foreach ($builderCases['builder_cases'] as $case) {
    Carbon::setTestNow($frozenNow);
    $overrides = [
        'app.url' => $builderCases['app_url'],
        'short-url.default_url' => $builderCases['default_url'],
    ];
    foreach ($case['config'] ?? [] as $k => $v) {
        $overrides['short-url.' . $k] = $v;
    }
    $app = bootApp($overrides);

    if (isset($case['existing_url_key'])) {
        ShortURL::create([
            'destination_url' => 'https://example.com/existing',
            'default_short_url' => $builderCases['default_url'] . '/short/' . $case['existing_url_key'],
            'url_key' => $case['existing_url_key'],
            'single_use' => false,
            'track_visits' => false,
            'activated_at' => $frozenNow,
        ]);
    }

    /** @var Builder $builder */
    $builder = $app->make('short-url.builder');

    $ok = true;
    $error = null;
    $result = null;

    try {
        if (array_key_exists('destination_url', $case)) {
            $builder->destinationUrl($case['destination_url']);
        }
        if (array_key_exists('url_key', $case)) {
            $builder->urlKey($case['url_key']);
        }
        if (array_key_exists('generate_key_using', $case)) {
            $builder->generateKeyUsing($case['generate_key_using']);
        }
        if (array_key_exists('secure', $case)) {
            $builder->secure($case['secure']);
        }
        if (array_key_exists('single_use', $case)) {
            $builder->singleUse($case['single_use']);
        }
        if (array_key_exists('forward_query_params', $case)) {
            $builder->forwardQueryParams($case['forward_query_params']);
        }
        if (array_key_exists('redirect_status_code', $case)) {
            $builder->redirectStatusCode($case['redirect_status_code']);
        }
        if (array_key_exists('track_visits', $case)) {
            $builder->trackVisits($case['track_visits']);
        }
        if (array_key_exists('track_ip_address', $case)) {
            $builder->trackIPAddress($case['track_ip_address']);
        }
        if (array_key_exists('track_operating_system', $case)) {
            $builder->trackOperatingSystem($case['track_operating_system']);
        }
        if (array_key_exists('track_operating_system_version', $case)) {
            $builder->trackOperatingSystemVersion($case['track_operating_system_version']);
        }
        if (array_key_exists('track_browser', $case)) {
            $builder->trackBrowser($case['track_browser']);
        }
        if (array_key_exists('track_browser_version', $case)) {
            $builder->trackBrowserVersion($case['track_browser_version']);
        }
        if (array_key_exists('track_referer_url', $case)) {
            $builder->trackRefererURL($case['track_referer_url']);
        }
        if (array_key_exists('track_device_type', $case)) {
            $builder->trackDeviceType($case['track_device_type']);
        }
        if (array_key_exists('activate_at', $case)) {
            $builder->activateAt(Carbon::parse($case['activate_at'], 'UTC'));
        }
        if (array_key_exists('deactivate_at', $case)) {
            $builder->deactivateAt(Carbon::parse($case['deactivate_at'], 'UTC'));
        }

        $shortUrl = $builder->make();
        $result = [
            'destination_url' => $shortUrl->destination_url,
            'default_short_url' => $shortUrl->default_short_url,
            'url_key' => $shortUrl->url_key,
            'single_use' => (bool) $shortUrl->single_use,
            'forward_query_params' => (bool) $shortUrl->forward_query_params,
            'track_visits' => (bool) $shortUrl->track_visits,
            'redirect_status_code' => (int) $shortUrl->redirect_status_code,
            'track_ip_address' => (bool) $shortUrl->track_ip_address,
            'track_operating_system' => (bool) $shortUrl->track_operating_system,
            'track_operating_system_version' => (bool) $shortUrl->track_operating_system_version,
            'track_browser' => (bool) $shortUrl->track_browser,
            'track_browser_version' => (bool) $shortUrl->track_browser_version,
            'track_referer_url' => (bool) $shortUrl->track_referer_url,
            'track_device_type' => (bool) $shortUrl->track_device_type,
            'activated_at' => formatUtc($shortUrl->activated_at),
            'deactivated_at' => formatUtc($shortUrl->deactivated_at),
            'tracking_enabled' => $shortUrl->trackingEnabled(),
            'tracking_fields' => $shortUrl->trackingFields(),
        ];
    } catch (ShortURLException $e) {
        $ok = false;
        $error = $e->getMessage();
    }

    $normalizedInput = $case;
    if (isset($normalizedInput['config']) && $normalizedInput['config'] === []) {
        $normalizedInput['config'] = (object) [];
    }

    $builderFixtures[] = [
        'id' => $case['id'],
        'input' => $normalizedInput,
        'ok' => $ok,
        'error' => $error,
        'result' => $result,
    ];
}

writeJson($fixturesDir . '/builder.json', [
    'frozen_now' => $builderCases['frozen_now'],
    'app_url' => $builderCases['app_url'],
    'default_url' => $builderCases['default_url'],
    'prefix_cases' => $prefixFixtures,
    'hashids_seed_cases' => $hashidsSeedFixtures,
    'builder_cases' => $builderFixtures,
]);

// ---------------------------------------------------------------------------
// 4. resolver-and-redirect.json
// ---------------------------------------------------------------------------
$redirectCases = readJson($casesDir . '/resolver-and-redirect.json');
$redirectNow = Carbon::parse($redirectCases['frozen_now'], 'UTC');
Carbon::setTestNow($redirectNow);

$redirectFixtures = [];
foreach ($redirectCases['redirect_cases'] as $case) {
    Carbon::setTestNow($redirectNow);
    $app = bootApp([
        'short-url.default_url' => 'https://short.example.test',
    ]);

    $eventsDispatched = [];
    $app->make('events')->listen(ShortURLVisited::class, static function (ShortURLVisited $event) use (&$eventsDispatched): void {
        $eventsDispatched[] = [
            'url_key' => $event->shortURL->url_key,
            'visit_short_url_id' => $event->shortURLVisit->short_url_id,
        ];
    });

    if ($case['short_url'] !== null) {
        $su = $case['short_url'];
        ShortURL::create([
            'destination_url' => $su['destination_url'],
            'default_short_url' => 'https://short.example.test/short/' . $su['url_key'],
            'url_key' => $su['url_key'],
            'single_use' => $su['single_use'] ?? false,
            'forward_query_params' => $su['forward_query_params'] ?? false,
            'track_visits' => $su['track_visits'] ?? true,
            'redirect_status_code' => $su['redirect_status_code'] ?? 301,
            'track_ip_address' => $su['track_ip_address'] ?? true,
            'track_operating_system' => $su['track_operating_system'] ?? true,
            'track_operating_system_version' => $su['track_operating_system_version'] ?? true,
            'track_browser' => $su['track_browser'] ?? true,
            'track_browser_version' => $su['track_browser_version'] ?? true,
            'track_referer_url' => $su['track_referer_url'] ?? true,
            'track_device_type' => $su['track_device_type'] ?? true,
            'activated_at' => isset($su['activated_at']) ? Carbon::parse($su['activated_at'], 'UTC') : $redirectNow,
            'deactivated_at' => isset($su['deactivated_at']) ? Carbon::parse($su['deactivated_at'], 'UTC') : null,
        ]);
    }

    $invokeOnce = static function () use ($app, $case): array {
        $reqSpec = $case['request'];
        $server = [
            'REMOTE_ADDR' => $reqSpec['ip'] ?? '192.0.2.10',
        ];
        if (array_key_exists('user_agent', $reqSpec)) {
            $server['HTTP_USER_AGENT'] = $reqSpec['user_agent'];
        }
        if (array_key_exists('referer', $reqSpec)) {
            $server['HTTP_REFERER'] = $reqSpec['referer'];
        }
        $request = Request::create('https://short.example.test' . $reqSpec['path'], 'GET', [], [], [], $server);
        $app->instance('request', $request);

        $pathWithoutQuery = parse_url($reqSpec['path'], PHP_URL_PATH);
        $segments = explode('/', trim((string) $pathWithoutQuery, '/'));
        $key = end($segments);

        $controller = new ShortURLController();
        $resolver = new Resolver(new ParserPhpDriver(), new Validation());

        try {
            $response = $controller($request, $resolver, $key);
            return [
                'status' => $response->getStatusCode(),
                'location' => $response->headers->get('Location'),
            ];
        } catch (Illuminate\Database\Eloquent\ModelNotFoundException) {
            return [
                'status' => 404,
                'location' => null,
            ];
        } catch (HttpExceptionInterface $e) {
            return [
                'status' => $e->getStatusCode(),
                'location' => null,
            ];
        }
    };

    $responses = [$invokeOnce()];
    if (!empty($case['repeat_request'])) {
        $responses[] = $invokeOnce();
    }

    $visits = [];
    foreach (ShortURLVisit::orderBy('id')->get() as $v) {
        $visits[] = [
            'ip_address' => $v->ip_address,
            'operating_system' => $v->operating_system,
            'operating_system_version' => $v->operating_system_version,
            'browser' => $v->browser,
            'browser_version' => $v->browser_version,
            'referer_url' => $v->referer_url,
            'device_type' => $v->device_type,
            'visited_at' => formatUtc($v->visited_at),
        ];
    }

    $redirectFixtures[] = [
        'id' => $case['id'],
        'input' => $case,
        'responses' => $responses,
        'visit_count' => count($visits),
        'visits' => $visits,
        'events_dispatched' => count($eventsDispatched),
    ];
}

$uaFixtures = [];
foreach ($redirectCases['user_agent_cases'] as $case) {
    $driver = (new ParserPhpDriver())->usingUserAgentString($case['user_agent']);
    $deviceType = match (true) {
        $driver->isDesktop() => ShortURLVisit::DEVICE_TYPE_DESKTOP,
        $driver->isMobile() => ShortURLVisit::DEVICE_TYPE_MOBILE,
        $driver->isTablet() => ShortURLVisit::DEVICE_TYPE_TABLET,
        $driver->isRobot() => ShortURLVisit::DEVICE_TYPE_ROBOT,
        default => null,
    };
    $uaFixtures[] = [
        'id' => $case['id'],
        'user_agent' => $case['user_agent'],
        'operating_system' => $driver->getOperatingSystem(),
        'operating_system_version' => $driver->getOperatingSystemVersion(),
        'browser' => $driver->getBrowser(),
        'browser_version' => $driver->getBrowserVersion(),
        'device_type' => $deviceType,
    ];
}

$deviceTypeConstants = [
    'mobile' => ShortURLVisit::DEVICE_TYPE_MOBILE,
    'desktop' => ShortURLVisit::DEVICE_TYPE_DESKTOP,
    'tablet' => ShortURLVisit::DEVICE_TYPE_TABLET,
    'robot' => ShortURLVisit::DEVICE_TYPE_ROBOT,
];

writeJson($fixturesDir . '/resolver-and-redirect.json', [
    'frozen_now' => $redirectCases['frozen_now'],
    'device_type_constants' => $deviceTypeConstants,
    'redirect_cases' => $redirectFixtures,
    'user_agent_cases' => $uaFixtures,
]);

// ---------------------------------------------------------------------------
// 5. manifest.json (provenance)
// ---------------------------------------------------------------------------
$lock = readJson(__DIR__ . '/composer.lock');
$trackedPackages = [
    'ashallendesign/laravel-config-validator',
    'ashallendesign/short-url',
    'hashids/hashids',
    'laravel/framework',
    'nesbot/carbon',
    'symfony/http-foundation',
    'whichbrowser/parser',
];
$packages = [];
foreach ($lock['packages'] as $pkg) {
    if (in_array($pkg['name'], $trackedPackages, true)) {
        $packages[$pkg['name']] = $pkg['version'];
    }
}
ksort($packages);

$builderCount = count($prefixFixtures) + count($hashidsSeedFixtures) + count($builderFixtures);
$redirectCount = count($redirectFixtures) + count($uaFixtures);
$fileCounts = [
    'builder.json' => $builderCount,
    'config-defaults.json' => count($configFixtures),
    'config-validation.json' => count($validationFixtures),
    'resolver-and-redirect.json' => $redirectCount,
];
ksort($fileCounts);

$manifest = [
    'format_version' => 1,
    'generator' => 'conformance/php/generate.php',
    'php' => PHP_VERSION,
    'extensions' => [
        'pdo_sqlite' => phpversion('pdo_sqlite') ?: 'unknown',
    ],
    'packages' => $packages,
    'files' => $fileCounts,
    'total_cases' => array_sum($fileCounts),
];
writeJson($fixturesDir . '/manifest.json', $manifest);
