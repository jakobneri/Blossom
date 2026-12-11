#include <metal_stdlib>
using namespace metal;

struct GraphUniforms {
    float4x4 viewProj;
    float4 cameraRight;
    float4 cameraUp;
    float4 cameraForward;
    float4 params; // x = nodeScale, y = time, z = unused, w = unused
};

struct NodeInstance {
    float4 positionAndRadius; // xyz = center, w = radius
    float4 color;             // rgb = node color, a = opacity
    float4 glowAndFlags;      // x = emissive, y = dimFactor (1.0 normal, 0.22 dimmed), z = unused, w = unused
    uint4 flags;              // x = shapeKind (0=sphere, 1=diamond/octa, 2=box, 3=triangle/tetra, 4=hexagon/dodeca), y = highlightState (0=dim, 1=normal, 2=neighbor, 3=selected)
};

struct CloudInstance {
    float4 positionAndRadius; // xyz = center, w = radius
    float4 color;
};

struct EdgeVertex {
    float4 position;
    float4 color;
};

struct NodeOut {
    float4 position [[position]];
    float2 uv;
    float4 color;
    float4 glowAndFlags;
    uint shapeKind [[flat]];
    uint highlightState [[flat]];
};

struct CloudOut {
    float4 position [[position]];
    float2 uv;
    float4 color;
};

struct EdgeOut {
    float4 position [[position]];
    float4 color;
};

constant float2 kQuadVertices[6] = {
    float2(-1.0, -1.0),
    float2( 1.0, -1.0),
    float2(-1.0,  1.0),
    float2(-1.0,  1.0),
    float2( 1.0, -1.0),
    float2( 1.0,  1.0)
};

// MARK: - Topic Clouds & Gas Threads

vertex CloudOut cloudVertex(
    uint vertexId [[vertex_id]],
    uint instanceId [[instance_id]],
    constant GraphUniforms &uniforms [[buffer(0)]],
    const device CloudInstance *clouds [[buffer(1)]]
) {
    CloudOut out;
    CloudInstance inst = clouds[instanceId];
    float2 quad = kQuadVertices[vertexId];
    float3 worldPos = inst.positionAndRadius.xyz
        + uniforms.cameraRight.xyz * (quad.x * inst.positionAndRadius.w)
        + uniforms.cameraUp.xyz * (quad.y * inst.positionAndRadius.w);
    out.position = uniforms.viewProj * float4(worldPos, 1.0);
    out.uv = quad;
    out.color = inst.color;
    return out;
}

fragment float4 cloudFragment(CloudOut in [[stage_in]]) {
    float d = length(in.uv);
    if (d >= 1.0) {
        discard_fragment();
    }
    // Exact radial gradient stops from web/src/graph/nebula.ts getPuffTexture()
    float falloff;
    if (d < 0.35) {
        falloff = mix(0.85, 0.35, d / 0.35);
    } else if (d < 0.70) {
        falloff = mix(0.35, 0.08, (d - 0.35) / 0.35);
    } else {
        falloff = mix(0.08, 0.0, (d - 0.70) / 0.30);
    }
    return float4(in.color.rgb, in.color.a * falloff);
}

// MARK: - Edges

vertex EdgeOut edgeVertex(
    uint vertexId [[vertex_id]],
    constant GraphUniforms &uniforms [[buffer(0)]],
    const device EdgeVertex *vertices [[buffer(1)]]
) {
    EdgeOut out;
    EdgeVertex v = vertices[vertexId];
    out.position = uniforms.viewProj * float4(v.position.xyz, 1.0);
    out.color = v.color;
    return out;
}

fragment float4 edgeFragment(EdgeOut in [[stage_in]]) {
    return in.color;
}

// MARK: - Nodes (Exact Web Nebula Imposter Shaders, Zero Depth-Box Artifacts)

vertex NodeOut nodeVertex(
    uint vertexId [[vertex_id]],
    uint instanceId [[instance_id]],
    constant GraphUniforms &uniforms [[buffer(0)]],
    const device NodeInstance *nodes [[buffer(1)]]
) {
    NodeOut out;
    NodeInstance inst = nodes[instanceId];
    float2 quad = kQuadVertices[vertexId];
    float highlightScale = (inst.flags.y == 3u) ? 1.42 : ((inst.flags.y == 2u) ? 1.12 : 1.0);
    float r = inst.positionAndRadius.w * uniforms.params.x * highlightScale;
    float3 worldPos = inst.positionAndRadius.xyz
        + uniforms.cameraRight.xyz * (quad.x * r)
        + uniforms.cameraUp.xyz * (quad.y * r);
    out.position = uniforms.viewProj * float4(worldPos, 1.0);
    out.uv = quad;
    out.color = inst.color;
    out.glowAndFlags = inst.glowAndFlags;
    out.shapeKind = inst.flags.x;
    out.highlightState = inst.flags.y;
    return out;
}

static float sdPolygonShape(float2 p, uint kind) {
    if (kind == 1u) {
        // Diamond / octahedron silhouette
        return (abs(p.x) + abs(p.y)) * 0.76 - 0.90;
    } else if (kind == 2u) {
        // Sharp box / square
        float2 d = abs(p) - float2(0.82);
        return length(max(d, 0.0)) + min(max(d.x, d.y), 0.0);
    } else if (kind == 3u) {
        // Triangle / tetrahedron silhouette
        float2 q = float2(p.x, -p.y + 0.14);
        const float k = sqrt(3.0);
        q.x = abs(q.x) - 0.90;
        q.y = q.y + 0.90 / k;
        if (q.x + k * q.y > 0.0) {
            q = float2(q.x - k * q.y, -k * q.x - q.y) * 0.5;
        }
        q.x -= clamp(q.x, -1.80, 0.0);
        return -length(q) * sign(q.y);
    } else {
        // Regular hexagon / dodecahedron silhouette (kind == 4u)
        const float3 k = float3(-0.866025404, 0.5, 0.577350269);
        float2 q = abs(p);
        q -= 2.0 * min(dot(k.xy, q), 0.0) * k.xy;
        q -= float2(clamp(q.x, -k.z * 0.86, k.z * 0.86), 0.86);
        return length(q) * sign(q.y);
    }
}

fragment float4 nodeFragment(NodeOut in [[stage_in]]) {
    float2 p = in.uv;
    float emissive = in.glowAndFlags.x;
    float dimFactor = in.glowAndFlags.y;
    float3 lightDir = normalize(float3(0.36, 0.6, 0.71));

    if (in.shapeKind == 0u) {
        // Exact sphere imposter matching web/src/graph/nebula.ts
        float r2 = dot(p, p);
        if (r2 > 1.0) {
            discard_fragment();
        }
        float z = sqrt(max(0.0, 1.0 - r2));
        float3 n = normalize(float3(p.x, p.y, z));
        float diff = max(0.0, dot(n, lightDir));
        float rim = (1.0 - z) * 0.18;
        float shade = 0.45 + diff * 0.55 + emissive + rim;
        float fw = max(fwidth(r2) * 1.5, 0.04);
        float edgeAA = 1.0 - smoothstep(1.0 - fw, 1.0, r2);
        if (edgeAA < 0.08) {
            discard_fragment();
        }
        float3 rgb = min(in.color.rgb * shade, float3(1.4)) * dimFactor;
        return float4(rgb, edgeAA * in.color.a);
    }

    float dist = sdPolygonShape(p, in.shapeKind);
    if (dist > 0.0) {
        discard_fragment();
    }

    float aa = max(fwidth(dist), 0.03);
    float edgeAA = 1.0 - smoothstep(-aa, 0.0, dist);
    if (edgeAA < 0.08) {
        discard_fragment();
    }

    float r2 = clamp(dot(p, p), 0.0, 0.92);
    float nz = sqrt(max(0.06, 1.0 - r2));
    float3 n = normalize(float3(p.x * 0.78, p.y * 0.78, nz));
    float diff = max(0.0, dot(n, lightDir));
    float rim = (1.0 - nz) * 0.18;
    float shade = 0.48 + diff * 0.52 + emissive + rim;
    float3 rgb = min(in.color.rgb * shade, float3(1.4)) * dimFactor;
    return float4(rgb, edgeAA * in.color.a);
}
