#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <pthread.h>
#include <unistd.h>

#include <libavcodec/avcodec.h>
#include <libavformat/avformat.h>
#include <libavutil/imgutils.h>
#include <libavutil/opt.h>
#include <libavutil/time.h>
#include <libswscale/swscale.h>

#include <pipewire/pipewire.h>
#include <spa/param/video/format-utils.h>
#include <spa/param/video/raw.h>
#include <spa/param/props.h>

typedef int (*wiredos_frame_cb_t)(uint32_t w, uint32_t h, const uint8_t *rgba, size_t len, void *ctx);

static const char *cuvid_name_for(enum AVCodecID id) {
    switch (id) {
        case AV_CODEC_ID_H264:  return "h264_cuvid";
        case AV_CODEC_ID_HEVC:  return "hevc_cuvid";
        case AV_CODEC_ID_AV1:   return "av1_cuvid";
        case AV_CODEC_ID_VP9:   return "vp9_cuvid";
        case AV_CODEC_ID_VP8:   return "vp8_cuvid";
        case AV_CODEC_ID_MJPEG: return "mjpeg_cuvid";
        default:                return NULL;
    }
}

static AVCodecContext *open_best_decoder(const AVCodecParameters *par) {
    const char *cuvid_name = cuvid_name_for(par->codec_id);
    if (cuvid_name) {
        const AVCodec *hw = avcodec_find_decoder_by_name(cuvid_name);
        if (hw) {
            AVCodecContext *ctx = avcodec_alloc_context3(hw);
            if (ctx) {
                if (avcodec_parameters_to_context(ctx, par) >= 0 &&
                    avcodec_open2(ctx, hw, NULL) >= 0) {
                    return ctx;
                }
                avcodec_free_context(&ctx);
            }
        }
    }
    const AVCodec *sw = avcodec_find_decoder(par->codec_id);
    if (!sw) return NULL;
    AVCodecContext *ctx = avcodec_alloc_context3(sw);
    if (!ctx) return NULL;
    ctx->thread_count = 0;
    if (avcodec_parameters_to_context(ctx, par) < 0 || avcodec_open2(ctx, sw, NULL) < 0) {
        avcodec_free_context(&ctx);
        return NULL;
    }
    return ctx;
}

static int decode_first_frame_rgba(
    AVFormatContext *fmt,
    AVCodecContext *dec,
    int vidx,
    uint32_t max_dim,
    wiredos_frame_cb_t cb,
    void *cb_ctx
) {
    AVPacket *pkt = av_packet_alloc();
    AVFrame *frame = av_frame_alloc();
    if (!pkt || !frame) {
        av_packet_free(&pkt);
        av_frame_free(&frame);
        return -1;
    }

    int ok = -1;
    while (av_read_frame(fmt, pkt) >= 0) {
        if (pkt->stream_index != vidx) {
            av_packet_unref(pkt);
            continue;
        }
        int send_rc = avcodec_send_packet(dec, pkt);
        av_packet_unref(pkt);
        if (send_rc < 0 && send_rc != AVERROR(EAGAIN)) {
            continue;
        }
        if (avcodec_receive_frame(dec, frame) == 0 && frame->width > 0 && frame->height > 0) {
            int sw = frame->width;
            int sh = frame->height;
            int tw = sw;
            int th = sh;
            if (max_dim > 0 && ((uint32_t)sw > max_dim || (uint32_t)sh > max_dim)) {
                double sx = (double)max_dim / (double)sw;
                double sy = (double)max_dim / (double)sh;
                double s = sx < sy ? sx : sy;
                tw = (int)(sw * s + 0.5);
                th = (int)(sh * s + 0.5);
                if (tw < 1) tw = 1;
                if (th < 1) th = 1;
            }
            struct SwsContext *sws = sws_getContext(
                sw, sh, (enum AVPixelFormat)frame->format,
                tw, th, AV_PIX_FMT_RGBA,
                SWS_BILINEAR, NULL, NULL, NULL
            );
            if (!sws) break;
            size_t len = (size_t)tw * (size_t)th * 4;
            uint8_t *rgba = (uint8_t *)malloc(len);
            if (!rgba) {
                sws_freeContext(sws);
                break;
            }
            uint8_t *dst_data[4] = { rgba, NULL, NULL, NULL };
            int dst_linesize[4] = { tw * 4, 0, 0, 0 };
            sws_scale(sws, (const uint8_t *const *)frame->data, frame->linesize, 0, sh, dst_data, dst_linesize);
            sws_freeContext(sws);
            ok = cb((uint32_t)tw, (uint32_t)th, rgba, len, cb_ctx);
            free(rgba);
            break;
        }
    }

    av_packet_free(&pkt);
    av_frame_free(&frame);
    return ok;
}

int wiredos_video_thumb(const char *path, uint32_t max_dim, wiredos_frame_cb_t cb, void *cb_ctx) {
    AVFormatContext *fmt = NULL;
    if (avformat_open_input(&fmt, path, NULL, NULL) < 0) return -1;
    if (avformat_find_stream_info(fmt, NULL) < 0) {
        avformat_close_input(&fmt);
        return -1;
    }
    int vidx = av_find_best_stream(fmt, AVMEDIA_TYPE_VIDEO, -1, -1, NULL, 0);
    if (vidx < 0) {
        avformat_close_input(&fmt);
        return -1;
    }
    AVStream *st = fmt->streams[vidx];
    AVCodecContext *dec = open_best_decoder(st->codecpar);
    if (!dec) {
        avformat_close_input(&fmt);
        return -1;
    }

    int64_t seek_ts = av_rescale_q(AV_TIME_BASE, AV_TIME_BASE_Q, st->time_base);
    if (st->start_time != AV_NOPTS_VALUE) {
        seek_ts += st->start_time;
    }
    if (av_seek_frame(fmt, vidx, seek_ts, AVSEEK_FLAG_BACKWARD) >= 0) {
        avcodec_flush_buffers(dec);
    }

    int rc = decode_first_frame_rgba(fmt, dec, vidx, max_dim, cb, cb_ctx);
    if (rc != 0) {
        av_seek_frame(fmt, vidx, 0, AVSEEK_FLAG_BACKWARD);
        avcodec_flush_buffers(dec);
        rc = decode_first_frame_rgba(fmt, dec, vidx, max_dim, cb, cb_ctx);
    }

    avcodec_free_context(&dec);
    avformat_close_input(&fmt);
    return rc;
}

int wiredos_video_stream(const char *path, wiredos_frame_cb_t cb, void *cb_ctx) {
    AVFormatContext *fmt = NULL;
    if (avformat_open_input(&fmt, path, NULL, NULL) < 0) return -1;
    if (avformat_find_stream_info(fmt, NULL) < 0) {
        avformat_close_input(&fmt);
        return -1;
    }
    int vidx = av_find_best_stream(fmt, AVMEDIA_TYPE_VIDEO, -1, -1, NULL, 0);
    if (vidx < 0) {
        avformat_close_input(&fmt);
        return -1;
    }
    AVStream *st = fmt->streams[vidx];
    AVCodecContext *dec = open_best_decoder(st->codecpar);
    if (!dec) {
        avformat_close_input(&fmt);
        return -1;
    }

    double fps = av_q2d(st->avg_frame_rate);
    if (fps < 1.0 || fps > 120.0) fps = 30.0;
    int64_t frame_us = (int64_t)(1000000.0 / fps);

    AVPacket *pkt = av_packet_alloc();
    AVFrame *frame = av_frame_alloc();
    struct SwsContext *sws = NULL;
    int cur_w = 0, cur_h = 0, cur_fmt = -1;
    uint8_t *rgba = NULL;
    size_t rgba_len = 0;
    int stopped = 0;
    int64_t next_t = av_gettime_relative();

    while (!stopped) {
        int r = av_read_frame(fmt, pkt);
        if (r == AVERROR_EOF) {
            av_seek_frame(fmt, vidx, 0, AVSEEK_FLAG_BACKWARD);
            avcodec_flush_buffers(dec);
            continue;
        }
        if (r < 0) break;
        if (pkt->stream_index != vidx) {
            av_packet_unref(pkt);
            continue;
        }
        int sr = avcodec_send_packet(dec, pkt);
        av_packet_unref(pkt);
        if (sr < 0 && sr != AVERROR(EAGAIN)) continue;

        while (avcodec_receive_frame(dec, frame) == 0) {
            if (frame->width <= 0 || frame->height <= 0) continue;
            if (!sws || cur_w != frame->width || cur_h != frame->height || cur_fmt != frame->format) {
                if (sws) sws_freeContext(sws);
                cur_w = frame->width;
                cur_h = frame->height;
                cur_fmt = frame->format;
                sws = sws_getContext(
                    cur_w, cur_h, (enum AVPixelFormat)cur_fmt,
                    cur_w, cur_h, AV_PIX_FMT_RGBA,
                    SWS_BILINEAR, NULL, NULL, NULL
                );
                size_t need = (size_t)cur_w * (size_t)cur_h * 4;
                if (need != rgba_len) {
                    free(rgba);
                    rgba = (uint8_t *)malloc(need);
                    rgba_len = rgba ? need : 0;
                }
            }
            if (!sws || !rgba) {
                stopped = 1;
                break;
            }
            uint8_t *dst_data[4] = { rgba, NULL, NULL, NULL };
            int dst_linesize[4] = { cur_w * 4, 0, 0, 0 };
            sws_scale(sws, (const uint8_t *const *)frame->data, frame->linesize, 0, cur_h, dst_data, dst_linesize);
            if (cb((uint32_t)cur_w, (uint32_t)cur_h, rgba, rgba_len, cb_ctx) != 0) {
                stopped = 1;
                break;
            }
            next_t += frame_us;
            int64_t now = av_gettime_relative();
            if (next_t > now) {
                av_usleep((unsigned int)(next_t - now));
            } else if (now - next_t > 200000) {
                next_t = now;
            }
        }
    }

    free(rgba);
    if (sws) sws_freeContext(sws);
    av_packet_free(&pkt);
    av_frame_free(&frame);
    avcodec_free_context(&dec);
    avformat_close_input(&fmt);
    return 0;
}

typedef struct {
    AVFormatContext *fmt;
    AVCodecContext *enc;
    AVStream *st;
    AVFrame *yuv;
    AVPacket *pkt;
    struct SwsContext *sws;
    enum AVPixelFormat src_fmt;
    int width;
    int height;
    int fps;
    int64_t pts;
} Mp4Writer;

static void mp4_writer_close(Mp4Writer *w) {
    if (!w) return;
    if (w->enc && w->fmt && w->st) {
        avcodec_send_frame(w->enc, NULL);
        while (avcodec_receive_packet(w->enc, w->pkt) == 0) {
            av_packet_rescale_ts(w->pkt, w->enc->time_base, w->st->time_base);
            w->pkt->stream_index = w->st->index;
            av_interleaved_write_frame(w->fmt, w->pkt);
            av_packet_unref(w->pkt);
        }
    }
    if (w->fmt) {
        av_write_trailer(w->fmt);
        if (!(w->fmt->oformat->flags & AVFMT_NOFILE) && w->fmt->pb) {
            avio_closep(&w->fmt->pb);
        }
        avformat_free_context(w->fmt);
    }
    if (w->sws) sws_freeContext(w->sws);
    av_packet_free(&w->pkt);
    av_frame_free(&w->yuv);
    avcodec_free_context(&w->enc);
    memset(w, 0, sizeof(*w));
}

static int mp4_writer_open(
    Mp4Writer *w,
    const char *path,
    int width,
    int height,
    int fps,
    enum AVPixelFormat src_fmt
) {
    memset(w, 0, sizeof(*w));
    int ew = width & ~1;
    int eh = height & ~1;
    if (ew < 16 || eh < 16) return -1;
    if (fps < 1) fps = 30;

    if (avformat_alloc_output_context2(&w->fmt, NULL, "mp4", path) < 0 || !w->fmt) {
        return -1;
    }

    const char *candidates[] = { "h264_nvenc", "libx264", "libopenh264", NULL };
    AVCodecContext *enc = NULL;
    for (int i = 0; candidates[i]; i++) {
        const AVCodec *codec = avcodec_find_encoder_by_name(candidates[i]);
        if (!codec) continue;
        AVCodecContext *c = avcodec_alloc_context3(codec);
        if (!c) continue;
        c->width = ew;
        c->height = eh;
        c->time_base = (AVRational){ 1, fps };
        c->framerate = (AVRational){ fps, 1 };
        c->gop_size = fps * 2;
        c->max_b_frames = 0;
        c->pix_fmt = (strcmp(candidates[i], "h264_nvenc") == 0) ? AV_PIX_FMT_NV12 : AV_PIX_FMT_YUV420P;
        c->bit_rate = 8000000;
        if (w->fmt->oformat->flags & AVFMT_GLOBALHEADER) {
            c->flags |= AV_CODEC_FLAG_GLOBAL_HEADER;
        }
        if (strcmp(candidates[i], "h264_nvenc") == 0) {
            av_opt_set(c->priv_data, "preset", "p4", 0);
            av_opt_set(c->priv_data, "tune", "ll", 0);
        } else if (strcmp(candidates[i], "libx264") == 0) {
            av_opt_set(c->priv_data, "preset", "veryfast", 0);
            av_opt_set(c->priv_data, "tune", "zerolatency", 0);
        }
        if (avcodec_open2(c, codec, NULL) == 0) {
            enc = c;
            break;
        }
        avcodec_free_context(&c);
    }
    if (!enc) {
        avformat_free_context(w->fmt);
        w->fmt = NULL;
        return -1;
    }
    w->enc = enc;
    w->st = avformat_new_stream(w->fmt, NULL);
    if (!w->st || avcodec_parameters_from_context(w->st->codecpar, enc) < 0) {
        mp4_writer_close(w);
        return -1;
    }
    w->st->time_base = enc->time_base;

    if (!(w->fmt->oformat->flags & AVFMT_NOFILE)) {
        if (avio_open(&w->fmt->pb, path, AVIO_FLAG_WRITE) < 0) {
            mp4_writer_close(w);
            return -1;
        }
    }
    AVDictionary *opts = NULL;
    av_dict_set(&opts, "movflags", "+faststart", 0);
    int hdr = avformat_write_header(w->fmt, &opts);
    av_dict_free(&opts);
    if (hdr < 0) {
        mp4_writer_close(w);
        return -1;
    }

    w->yuv = av_frame_alloc();
    w->pkt = av_packet_alloc();
    if (!w->yuv || !w->pkt) {
        mp4_writer_close(w);
        return -1;
    }
    w->yuv->format = enc->pix_fmt;
    w->yuv->width = ew;
    w->yuv->height = eh;
    if (av_frame_get_buffer(w->yuv, 32) < 0) {
        mp4_writer_close(w);
        return -1;
    }

    w->sws = sws_getContext(
        width, height, src_fmt,
        ew, eh, enc->pix_fmt,
        SWS_FAST_BILINEAR, NULL, NULL, NULL
    );
    if (!w->sws) {
        mp4_writer_close(w);
        return -1;
    }
    w->src_fmt = src_fmt;
    w->width = width;
    w->height = height;
    w->fps = fps;
    w->pts = 0;
    return 0;
}

static int mp4_writer_push(Mp4Writer *w, const uint8_t *data, int stride) {
    if (av_frame_make_writable(w->yuv) < 0) return -1;
    const uint8_t *src_data[4] = { data, NULL, NULL, NULL };
    int src_linesize[4] = { stride, 0, 0, 0 };
    sws_scale(w->sws, src_data, src_linesize, 0, w->height, w->yuv->data, w->yuv->linesize);
    w->yuv->pts = w->pts++;
    int sr = avcodec_send_frame(w->enc, w->yuv);
    if (sr < 0) return sr;
    while (avcodec_receive_packet(w->enc, w->pkt) == 0) {
        av_packet_rescale_ts(w->pkt, w->enc->time_base, w->st->time_base);
        w->pkt->stream_index = w->st->index;
        av_interleaved_write_frame(w->fmt, w->pkt);
        av_packet_unref(w->pkt);
    }
    return 0;
}

int wiredos_record_pipe(uint32_t width, uint32_t height, uint32_t fps, const char *path) {
    Mp4Writer w;
    if (mp4_writer_open(&w, path, (int)width, (int)height, (int)fps, AV_PIX_FMT_RGBA) < 0) {
        return -1;
    }
    size_t frame_len = (size_t)width * (size_t)height * 4;
    uint8_t *buf = (uint8_t *)malloc(frame_len);
    if (!buf) {
        mp4_writer_close(&w);
        return -1;
    }
    int rc = 0;
    while (1) {
        size_t got = 0;
        while (got < frame_len) {
            ssize_t n = read(STDIN_FILENO, buf + got, frame_len - got);
            if (n == 0) {
                goto done;
            }
            if (n < 0) {
                rc = -1;
                goto done;
            }
            got += (size_t)n;
        }
        if (mp4_writer_push(&w, buf, (int)width * 4) < 0) {
            rc = -1;
            break;
        }
    }
done:
    free(buf);
    mp4_writer_close(&w);
    return rc;
}

typedef struct {
    struct pw_main_loop *loop;
    struct pw_stream *stream;
    struct spa_video_info_raw info;
    Mp4Writer writer;
    int writer_open;
    const char *path;
    int error;
} PortalCtx;

static enum AVPixelFormat spa_to_av_fmt(enum spa_video_format fmt) {
    switch (fmt) {
        case SPA_VIDEO_FORMAT_BGRx:
        case SPA_VIDEO_FORMAT_BGRA: return AV_PIX_FMT_BGRA;
        case SPA_VIDEO_FORMAT_RGBx:
        case SPA_VIDEO_FORMAT_RGBA: return AV_PIX_FMT_RGBA;
        default:                    return AV_PIX_FMT_NONE;
    }
}

static void on_pw_param_changed(void *userdata, uint32_t id, const struct spa_pod *param) {
    PortalCtx *ctx = (PortalCtx *)userdata;
    if (!param || id != SPA_PARAM_Format) return;
    if (spa_format_video_raw_parse(param, &ctx->info) < 0) return;
    enum AVPixelFormat avfmt = spa_to_av_fmt(ctx->info.format);
    if (avfmt == AV_PIX_FMT_NONE || ctx->info.size.width == 0 || ctx->info.size.height == 0) {
        ctx->error = -1;
        pw_main_loop_quit(ctx->loop);
        return;
    }
    int fps = 30;
    if (ctx->info.framerate.num > 0 && ctx->info.framerate.denom > 0) {
        fps = (int)(ctx->info.framerate.num / ctx->info.framerate.denom);
        if (fps < 1 || fps > 120) fps = 30;
    }
    if (ctx->writer_open) {
        mp4_writer_close(&ctx->writer);
        ctx->writer_open = 0;
    }
    if (mp4_writer_open(&ctx->writer, ctx->path, (int)ctx->info.size.width, (int)ctx->info.size.height, fps, avfmt) == 0) {
        ctx->writer_open = 1;
    } else {
        ctx->error = -1;
        pw_main_loop_quit(ctx->loop);
    }
}

static void on_pw_process(void *userdata) {
    PortalCtx *ctx = (PortalCtx *)userdata;
    struct pw_buffer *b = pw_stream_dequeue_buffer(ctx->stream);
    if (!b) return;
    struct spa_data *d = &b->buffer->datas[0];
    if (ctx->writer_open && d->data && d->chunk && d->chunk->size > 0) {
        uint8_t *ptr = (uint8_t *)d->data + d->chunk->offset;
        int stride = d->chunk->stride > 0 ? d->chunk->stride : (int)ctx->info.size.width * 4;
        if (mp4_writer_push(&ctx->writer, ptr, stride) < 0) {
            ctx->error = -1;
            pw_main_loop_quit(ctx->loop);
        }
    }
    pw_stream_queue_buffer(ctx->stream, b);
}

static const struct pw_stream_events pw_events = {
    PW_VERSION_STREAM_EVENTS,
    .param_changed = on_pw_param_changed,
    .process = on_pw_process,
};

static void *stdin_stop_thread(void *userdata) {
    PortalCtx *ctx = (PortalCtx *)userdata;
    uint8_t buf[64];
    ssize_t _n = read(STDIN_FILENO, buf, sizeof(buf));
    (void)_n;
    pw_main_loop_quit(ctx->loop);
    return NULL;
}

int wiredos_record_portal(int fd, uint32_t node_id, const char *path) {
    pw_init(NULL, NULL);
    PortalCtx ctx;
    memset(&ctx, 0, sizeof(ctx));
    ctx.path = path;
    ctx.loop = pw_main_loop_new(NULL);
    if (!ctx.loop) return -1;

    struct pw_context *pw_ctx = pw_context_new(pw_main_loop_get_loop(ctx.loop), NULL, 0);
    if (!pw_ctx) {
        pw_main_loop_destroy(ctx.loop);
        return -1;
    }
    struct pw_core *core = pw_context_connect_fd(pw_ctx, dup(fd), NULL, 0);
    if (!core) {
        pw_context_destroy(pw_ctx);
        pw_main_loop_destroy(ctx.loop);
        return -1;
    }

    ctx.stream = pw_stream_new(
        core,
        "wiredos-record-portal",
        pw_properties_new(
            PW_KEY_MEDIA_TYPE, "Video",
            PW_KEY_MEDIA_CATEGORY, "Capture",
            PW_KEY_MEDIA_ROLE, "Screen",
            NULL
        )
    );
    if (!ctx.stream) {
        pw_core_disconnect(core);
        pw_context_destroy(pw_ctx);
        pw_main_loop_destroy(ctx.loop);
        return -1;
    }

    struct spa_hook listener;
    memset(&listener, 0, sizeof(listener));
    pw_stream_add_listener(ctx.stream, &listener, &pw_events, &ctx);

    uint8_t pod_buf[1024];
    struct spa_pod_builder b = SPA_POD_BUILDER_INIT(pod_buf, sizeof(pod_buf));
    const struct spa_pod *params[1];
    params[0] = spa_pod_builder_add_object(
        &b,
        SPA_TYPE_OBJECT_Format, SPA_PARAM_EnumFormat,
        SPA_FORMAT_mediaType, SPA_POD_Id(SPA_MEDIA_TYPE_video),
        SPA_FORMAT_mediaSubtype, SPA_POD_Id(SPA_MEDIA_SUBTYPE_raw),
        SPA_FORMAT_VIDEO_format, SPA_POD_CHOICE_ENUM_Id(
            4,
            SPA_VIDEO_FORMAT_BGRx,
            SPA_VIDEO_FORMAT_BGRA,
            SPA_VIDEO_FORMAT_RGBx,
            SPA_VIDEO_FORMAT_RGBA
        )
    );

    if (pw_stream_connect(
            ctx.stream,
            PW_DIRECTION_INPUT,
            node_id,
            PW_STREAM_FLAG_AUTOCONNECT | PW_STREAM_FLAG_MAP_BUFFERS,
            params,
            1
        ) < 0) {
        pw_stream_destroy(ctx.stream);
        pw_core_disconnect(core);
        pw_context_destroy(pw_ctx);
        pw_main_loop_destroy(ctx.loop);
        return -1;
    }

    pthread_t th;
    int th_ok = pthread_create(&th, NULL, stdin_stop_thread, &ctx) == 0;
    pw_main_loop_run(ctx.loop);
    if (th_ok) {
        pthread_cancel(th);
        pthread_join(th, NULL);
    }

    if (ctx.writer_open) {
        mp4_writer_close(&ctx.writer);
    }
    pw_stream_destroy(ctx.stream);
    pw_core_disconnect(core);
    pw_context_destroy(pw_ctx);
    pw_main_loop_destroy(ctx.loop);
    pw_deinit();
    return ctx.error;
}
