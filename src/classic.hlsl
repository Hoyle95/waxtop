cbuffer Lava : register(b0) {
    float4 blobs[160];
    float4 back, low, high;
    float2 size;
    float light;
    float count, time, far;
    float2 origin;
};

float4 vs(uint id : SV_VertexID) : SV_Position {
    return float4(id == 2 ? 3 : -1, id == 1 ? 3 : -1, 0, 1);
}

float4 ps(float4 at : SV_Position) : SV_Target {
    at.xy += origin;
    float2 px = float2(at.x, size.y - at.y);
    float2 p = px / size.y;
    float heat = .10 / (p.y * 9. + .16) + .07 / ((1. - p.y) * 9. + .16);
    for (int i = 0; i < (int)count; i++) {
        float2 d = p - blobs[i].xy;
        d.y *= .86;
        heat += blobs[i].z * blobs[i].z / (dot(d, d) + .0004);
    }
    float3 lava = lerp(low.rgb, high.rgb, smoothstep(0., 1., p.y));
    float edge = max(fwidth(heat) * .75, 1e-5);
    float body = smoothstep(1. - edge, 1. + edge, heat), deep = smoothstep(0., 2.4, log(max(heat, 1.)));
    float3 glow = back.rgb + (lava - back.rgb) * smoothstep(.15, 1., heat) * lerp(.42, .3, light);
    float3 c = lerp(glow, lerp(lava * lerp(.8, .95, light), lava + (1. - lava) * .14, deep), body);
    c += (frac(sin(dot(px, float2(12.9898, 78.233))) * 43758.5453) - .5) / 160.;
    return float4(c, 1.);
}
