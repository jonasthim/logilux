#include <time.h>
#include <stddef.h>
#include <stdio.h>
#include <linux/videodev2.h>
int main(void) {
    printf("{\"format\":%zu,\"fmt_offset\":%zu,\"pix_format\":%zu,"
           "\"buffer\":%zu,\"buffer_memory_offset\":%zu,\"buffer_m_offset\":%zu,"
           "\"buffer_length_offset\":%zu,\"requestbuffers\":%zu,\"capability\":%zu,"
           "\"fmtdesc\":%zu,\"frmsizeenum\":%zu,\"frmivalenum\":%zu,\"streamparm\":%zu,"
           "\"interval_min\":%zu,\"interval_max\":%zu,\"interval_step\":%zu,"
           "\"stream_interval\":%zu,\"timeperframe\":%u,"
           "\"querycap\":%lu,\"g_fmt\":%lu,\"s_fmt\":%lu,\"reqbufs\":%lu,"
           "\"querybuf\":%lu,\"qbuf\":%lu,\"dqbuf\":%lu,\"streamon\":%lu,\"streamoff\":%lu,"
           "\"enum_fmt\":%lu,\"enum_sizes\":%lu,\"enum_intervals\":%lu,\"g_parm\":%lu,\"s_parm\":%lu,"
           "\"ext_pix_format\":%u,\"priv_magic\":%u}\n",
           sizeof(struct v4l2_format),offsetof(struct v4l2_format,fmt),
           sizeof(struct v4l2_pix_format),sizeof(struct v4l2_buffer),
           offsetof(struct v4l2_buffer,memory),offsetof(struct v4l2_buffer,m),
           offsetof(struct v4l2_buffer,length),sizeof(struct v4l2_requestbuffers),
           sizeof(struct v4l2_capability),sizeof(struct v4l2_fmtdesc),
           sizeof(struct v4l2_frmsizeenum),sizeof(struct v4l2_frmivalenum),
           sizeof(struct v4l2_streamparm),
           offsetof(struct v4l2_frmivalenum,stepwise.min),
           offsetof(struct v4l2_frmivalenum,stepwise.max),
           offsetof(struct v4l2_frmivalenum,stepwise.step),
           offsetof(struct v4l2_streamparm,parm.capture.timeperframe),V4L2_CAP_TIMEPERFRAME,
           (unsigned long)VIDIOC_QUERYCAP,
           (unsigned long)VIDIOC_G_FMT,(unsigned long)VIDIOC_S_FMT,
           (unsigned long)VIDIOC_REQBUFS,(unsigned long)VIDIOC_QUERYBUF,
           (unsigned long)VIDIOC_QBUF,(unsigned long)VIDIOC_DQBUF,
           (unsigned long)VIDIOC_STREAMON,(unsigned long)VIDIOC_STREAMOFF,
           (unsigned long)VIDIOC_ENUM_FMT,(unsigned long)VIDIOC_ENUM_FRAMESIZES,
           (unsigned long)VIDIOC_ENUM_FRAMEINTERVALS,(unsigned long)VIDIOC_G_PARM,
           (unsigned long)VIDIOC_S_PARM,V4L2_CAP_EXT_PIX_FORMAT,V4L2_PIX_FMT_PRIV_MAGIC);
}
