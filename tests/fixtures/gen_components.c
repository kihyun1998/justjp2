#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "openjpeg.h"

typedef struct {
    unsigned dx, dy, prec, sgnd;
} comp_spec;

typedef struct {
    const char *name;
    unsigned x0, y0, x1, y1;
    unsigned tx0, ty0, tdx, tdy;
    int resolutions;
    int irreversible;
    float rate;
    OPJ_PROG_ORDER order;
    int precincts;
    unsigned ncomps;
    comp_spec comps[4];
} fixture_spec;

static const fixture_spec fixtures[] = {
    {"sub_420", 0, 0, 29, 23, 0, 0, 0, 0, 3, 0, 0, OPJ_LRCP, 0,
     3, {{1, 1, 8, 0}, {2, 2, 8, 0}, {2, 2, 8, 0}}},
    {"sub_420_lossy", 0, 0, 29, 23, 0, 0, 0, 0, 3, 1, 4, OPJ_LRCP, 0,
     3, {{1, 1, 8, 0}, {2, 2, 8, 0}, {2, 2, 8, 0}}},
    {"sub_offset_rpcl", 5, 3, 66, 48, 3, 1, 16, 16, 3, 0, 0, OPJ_RPCL, 1,
     3, {{1, 1, 8, 0}, {2, 2, 8, 0}, {4, 2, 8, 0}}},
    {"sub_offset_pcrl", 5, 3, 66, 48, 3, 1, 16, 16, 3, 0, 0, OPJ_PCRL, 1,
     3, {{1, 1, 8, 0}, {2, 2, 8, 0}, {4, 2, 8, 0}}},
    {"sub_offset_cprl", 5, 3, 66, 48, 3, 1, 16, 16, 3, 0, 0, OPJ_CPRL, 1,
     3, {{1, 1, 8, 0}, {2, 2, 8, 0}, {3, 2, 8, 0}}},
    {"offset_gray", 7, 5, 68, 50, 2, 3, 23, 19, 3, 0, 0, OPJ_LRCP, 0,
     1, {{1, 1, 8, 0}}},
    {"depths", 0, 0, 29, 23, 0, 0, 0, 0, 3, 0, 0, OPJ_LRCP, 0,
     4, {{1, 1, 12, 0}, {1, 1, 8, 1}, {2, 1, 4, 0}, {1, 2, 16, 1}}},
};

static unsigned ceil_div(unsigned a, unsigned b)
{
    return (a + b - 1) / b;
}

static int sample(unsigned c, unsigned x, unsigned y, const comp_spec *spec)
{
    unsigned h = (x * 73856093u) ^ (y * 19349663u) ^ (c * 83492791u);
    long range = 1L << spec->prec;
    long v = ((long)(x * 7 + y * 5 + c * 31) * range / 97 + (long)(h % 13)) % range;
    return (int)(spec->sgnd ? v - range / 2 : v);
}

static int write_fixture(const fixture_spec *f)
{
    opj_image_cmptparm_t params[4];
    opj_cparameters_t cp;
    opj_image_t *image;
    opj_codec_t *codec;
    opj_stream_t *stream;
    char path[64];
    unsigned c, x, y;
    int ok;

    memset(params, 0, sizeof(params));
    for (c = 0; c < f->ncomps; c++) {
        const comp_spec *s = &f->comps[c];
        params[c].dx = s->dx;
        params[c].dy = s->dy;
        params[c].x0 = ceil_div(f->x0, s->dx);
        params[c].y0 = ceil_div(f->y0, s->dy);
        /* OpenJPEG's encoder reads a component with a stride of
           ceil((x1 - x0) / dx) (j2k.c, opj_get_tile_dimensions), wider than
           T.800 B-1 when x0 is not a multiple of dx. */
        params[c].w = ceil_div(f->x1 - f->x0, s->dx);
        params[c].h = ceil_div(f->y1 - f->y0, s->dy);
        params[c].prec = s->prec;
        params[c].sgnd = s->sgnd;
    }
    image = opj_image_create(f->ncomps, params, OPJ_CLRSPC_UNKNOWN);
    if (!image) {
        return 0;
    }
    image->x0 = f->x0;
    image->y0 = f->y0;
    image->x1 = f->x1;
    image->y1 = f->y1;
    for (c = 0; c < f->ncomps; c++) {
        opj_image_comp_t *comp = &image->comps[c];
        for (y = 0; y < comp->h; y++) {
            for (x = 0; x < comp->w; x++) {
                comp->data[y * comp->w + x] =
                    sample(c, comp->x0 + x, comp->y0 + y, &f->comps[c]);
            }
        }
    }

    opj_set_default_encoder_parameters(&cp);
    cp.numresolution = f->resolutions;
    cp.irreversible = f->irreversible;
    cp.prog_order = f->order;
    cp.tcp_mct = 0;
    cp.tcp_numlayers = 1;
    cp.cp_disto_alloc = 1;
    cp.tcp_rates[0] = f->rate;
    cp.image_offset_x0 = (int)f->x0;
    cp.image_offset_y0 = (int)f->y0;
    if (f->tdx) {
        cp.tile_size_on = OPJ_TRUE;
        cp.cp_tx0 = (int)f->tx0;
        cp.cp_ty0 = (int)f->ty0;
        cp.cp_tdx = (int)f->tdx;
        cp.cp_tdy = (int)f->tdy;
    }
    if (f->precincts) {
        cp.csty |= 0x01;
        cp.res_spec = 2;
        cp.prcw_init[0] = 16;
        cp.prch_init[0] = 8;
        cp.prcw_init[1] = 8;
        cp.prch_init[1] = 8;
    }

    codec = opj_create_compress(OPJ_CODEC_J2K);
    snprintf(path, sizeof(path), "%s.j2k", f->name);
    stream = opj_stream_create_default_file_stream(path, OPJ_FALSE);
    ok = codec && stream && opj_setup_encoder(codec, &cp, image) &&
         opj_start_compress(codec, image, stream) && opj_encode(codec, stream) &&
         opj_end_compress(codec, stream);
    if (stream) {
        opj_stream_destroy(stream);
    }
    if (codec) {
        opj_destroy_codec(codec);
    }
    opj_image_destroy(image);
    return ok;
}

static int write_reference(const char *name, unsigned reduce)
{
    opj_dparameters_t dp;
    opj_codec_t *codec;
    opj_stream_t *stream;
    opj_image_t *image = NULL;
    char path[96];
    unsigned c;
    int ok;

    opj_set_default_decoder_parameters(&dp);
    dp.cp_reduce = reduce;
    snprintf(path, sizeof(path), "%s.j2k", name);
    codec = opj_create_decompress(OPJ_CODEC_J2K);
    stream = opj_stream_create_default_file_stream(path, OPJ_TRUE);
    ok = codec && stream && opj_setup_decoder(codec, &dp) &&
         opj_read_header(stream, codec, &image) &&
         opj_decode(codec, stream, image) && opj_end_decompress(codec, stream);
    for (c = 0; ok && c < image->numcomps; c++) {
        const opj_image_comp_t *comp = &image->comps[c];
        unsigned bytes = comp->prec <= 8 ? 1 : comp->prec <= 16 ? 2 : 4;
        size_t i;
        int b;
        FILE *out;
        if (reduce) {
            snprintf(path, sizeof(path), "%s_r%u_%u.pgx", name, reduce, c);
        } else {
            snprintf(path, sizeof(path), "%s_%u.pgx", name, c);
        }
        out = fopen(path, "wb");
        if (!out) {
            ok = 0;
            break;
        }
        fprintf(out, "PG ML %c %u %u %u\n", comp->sgnd ? '-' : '+', comp->prec,
                comp->w, comp->h);
        for (i = 0; i < (size_t)comp->w * comp->h; i++) {
            for (b = (int)bytes - 1; b >= 0; b--) {
                fputc((int)(((unsigned)comp->data[i] >> (8 * b)) & 0xFF), out);
            }
        }
        fclose(out);
    }
    if (stream) {
        opj_stream_destroy(stream);
    }
    if (codec) {
        opj_destroy_codec(codec);
    }
    opj_image_destroy(image);
    return ok;
}

int main(int argc, char **argv)
{
    size_t i;
    if (argc == 3) {
        if (!write_reference(argv[1], (unsigned)atoi(argv[2]))) {
            fprintf(stderr, "failed to decode %s.j2k\n", argv[1]);
            return 1;
        }
        return 0;
    }
    for (i = 0; i < sizeof(fixtures) / sizeof(fixtures[0]); i++) {
        if (!write_fixture(&fixtures[i])) {
            fprintf(stderr, "failed to write %s.j2k\n", fixtures[i].name);
            return 1;
        }
    }
    return 0;
}
