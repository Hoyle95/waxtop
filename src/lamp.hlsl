cbuffer Lava : register(b0) {
    float4 blobs[160];
    float4 liquid, hot, wax;
    float2 size;
    float light, count, time, far;
    float2 origin;
    float4 shape[160];
    float4 grid;
    uint4 tiles[576];
    uint4 lists[2048];
    float4 columns;
    float4 pools[128];
};

static const float K = 2.2;

struct Tile { float4 at : SV_Position; nointerpolation uint3 list : LIST; };

Tile vs(uint id : SV_VertexID, uint tile : SV_InstanceID) {
    static const float2 corners[6] = { float2(0, 0), float2(1, 0), float2(0, 1), float2(0, 1), float2(1, 0), float2(1, 1) };
    uint across = (uint)grid.x;
    float2 px = min((float2(tile % across, tile / across) + corners[id]) * grid.y, grid.zw);
    Tile t;
    t.at = float4(px.x / grid.z * 2. - 1., 1. - px.y / grid.w * 2., 0., 1.);
    t.list = tiles[tile].xyz;
    return t;
}

float2 column(float k) { uint i = (uint)clamp(k, 0., columns.y); return i & 1 ? pools[i >> 1].zw : pools[i >> 1].xy; }

struct Wax { float inside; float depth; float3 normal; };

Wax solve(float2 p, uint first, uint last, bool pools) {
    float4 part[24];
    int n = 0;
    float sum = 0.;
    [loop] for (uint at = first; at < last; at++) {
        uint i = lists[at >> 2][at & 3];
        float4 s = shape[i];
        float2 d = p - blobs[i].xy, lean = float2(dot(d, s.xy), dot(d, s.yz));
        float here = exp(K * (1. - dot(d, lean)));
        sum += here;
        [branch] if (here > .001 && n < 22) part[n++] = float4(lean * K, K * s.w, here);
    }
    if (pools) {
        float wave = .012 * sin(p.x * 3.1 + time * .11) + .009 * sin(p.x * 5.3 - time * .07);
        float s = p.x * columns.x, k = floor(s + .5), f = s - k;
        float2 l = column(k - 1.), m = column(k), r = column(k + 1.);
        float2 bulge = l * .5 * (.5 - f) * (.5 - f) + m * (.75 - f * f) + r * .5 * (.5 + f) * (.5 + f);
        float2 tilt = (r * (.5 + f) - m * 2. * f - l * (.5 - f)) * columns.x * float2(-1., 1.);
        float2 d = float2(max(p.y + .10 - wave - bulge.x, 0.), min(p.y - 1.11 - wave + bulge.y, 0.)), inv = 1. / float2(.15 * .15, .125 * .125);
        for (int j = 0; j < 2; j++) {
            float here = exp(K * (1. - d[j] * d[j] * inv[j]));
            sum += here;
            [branch] if (here > .001) part[n++] = float4(d[j] * tilt[j] * inv[j] * K, d[j] * inv[j] * K, K * inv[j], here);
        }
    }
    Wax w;
    w.inside = log(max(sum, 1e-12));
    w.depth = 0.; w.normal = float3(0., 0., 1.);
    [branch] if (w.inside < -.6) return w;
    float u = 0.;
    float3 lean = 0.;
    [loop] for (int step = 0; step < 7; step++) {
        float total = 0.;
        lean = 0.;
        [loop] for (int k = 0; k < n; k++) { float e = part[k].w * exp(-part[k].z * u); total += e; lean += e * part[k].xyz; }
        float off = log(max(total, 1e-12));
        if (step == 6 || abs(off) < .002) break;
        u = max(0., u + off * total / max(lean.z, 1e-9));
        if (u == 0.) break;
    }
    w.depth = sqrt(u);
    w.normal = normalize(float3(lean.xy, lean.z * w.depth) + float3(0., 0., 1e-6));
    return w;
}

float3 shade(Wax w, float2 p, float wide) {
    float3 n = w.normal;
    float heat = lerp(1.5, .42, smoothstep(-.05, .95, p.y));
    float3 bulb = normalize(float3((.5 - p.x / wide) * .8, -.75, .38));
    float3 body = lerp(hot.rgb, wax.rgb, smoothstep(0., .75, p.y));

    float lit = saturate((dot(n, bulb) + .65) / 1.65);
    float3 through = exp(-w.depth * 2. * 5.5 * (1.08 - body));
    float3 c = body * (.035 + .3 * light + heat * (1.25 * pow(lit, 2.6) + .30 * through));
    c += hot.rgb * heat * .20 * exp(-w.depth * 14.);
    c += hot.rgb * .75 * exp(-max(p.y, 0.) * 13.);

    float rim = pow(1. - saturate(n.z), 4.);
    c += liquid.rgb * rim * heat * .5;
    float3 window = normalize(float3(-.42, .62, .85));
    float shine = saturate(dot(n, window));
    c += (.30 * pow(shine, 90.) + .045 * pow(shine, 10.)) * lerp(body, 1., .65);
    return c;
}

float halo(float inside, float reach) {
    float distance = sqrt(max(0., 1. - min(inside, 0.) / K));
    return exp(-(distance - 1.) * reach);
}

float4 ps(Tile tile) : SV_Target {
    float4 at = tile.at;
    at.xy += origin;
    float2 p = float2(at.x, size.y - at.y) / size.y;
    float wide = size.x / size.y;

    float2 q = p + .011 * float2(sin(p.y * 7.3 + time * .19) + .6 * sin(p.y * 13.1 - time * .13 + p.x * 3.),
                                 sin(p.x * 6.1 - time * .15) + .6 * sin(p.x * 11.7 + time * .11 + p.y * 4.));

    Wax back = solve(q, tile.list.x, tile.list.x + tile.list.y, false), front = solve(q, tile.list.x + tile.list.y, tile.list.x + tile.list.z, true);

    float side = (p.x / wide - .5) * 2.;
    float glow = exp(-p.y * 3.) * (1. - .55 * side * side);
    float haze = .5 + .25 * sin(p.x * 2.3 + sin(p.y * 3.1 + time * .05) * 1.4 + time * .03) + .25 * sin(p.y * 4.1 - p.x * 1.7 - time * .06);
    float3 water = liquid.rgb * (.010 + .20 * glow + .012 * haze);
    water = lerp(water, lerp(1.5, liquid.rgb * 1.6, .14 + .22 * glow), light);

    float heat = lerp(1., .4, p.y);
    float3 aura = lerp(hot.rgb, wax.rgb, p.y) * heat * lerp(1., .15, light);
    float3 c = water + aura * .035 * halo(back.inside, 1.8);

    float blur = max(fwidth(back.inside), .16);
    float seen = smoothstep(-blur, blur, back.inside);
    [branch] if (seen > 0.) c = lerp(c, lerp(shade(back, p, wide) * .5, water, .38), seen);

    c += aura * .13 * halo(front.inside, 2.6);
    float edge = max(fwidth(front.inside) * .75, 1e-5);
    seen = smoothstep(-edge, edge, front.inside);
    [branch] if (seen > 0.) c = lerp(c, shade(front, p, wide), seen);

    c = 1. - exp(-c * 1.5);
    c = c <= .0031308 ? c * 12.92 : 1.055 * pow(max(c, 1e-6), 1. / 2.4) - .055;
    float2 r = frac(sin(float2(dot(at.xy, float2(12.9898, 78.233)), dot(at.xy, float2(39.346, 11.135)))) * 43758.5453);
    return float4(c + (r.x + r.y - 1.) / 255., 1.);
}
