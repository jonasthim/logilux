#include <stddef.h>
#include <stdio.h>
#include <sys/ioctl.h>
#include <sound/asound.h>

int main(void) {
    printf("{\"id\":%zu,\"list\":%zu,\"list_pointer_offset\":%zu,\"list_ioctl\":%lu,\"info\":%zu,\"value\":%zu,\"range_offset\":%zu,"
           "\"values_offset\":%zu,\"info_ioctl\":%lu,\"read_ioctl\":%lu,\"write_ioctl\":%lu}\n",
           sizeof(struct snd_ctl_elem_id), sizeof(struct snd_ctl_elem_list),
           offsetof(struct snd_ctl_elem_list, pids), (unsigned long)SNDRV_CTL_IOCTL_ELEM_LIST,
           sizeof(struct snd_ctl_elem_info),
           sizeof(struct snd_ctl_elem_value), offsetof(struct snd_ctl_elem_info, value.integer),
           offsetof(struct snd_ctl_elem_value, value.integer.value),
           (unsigned long)SNDRV_CTL_IOCTL_ELEM_INFO, (unsigned long)SNDRV_CTL_IOCTL_ELEM_READ,
           (unsigned long)SNDRV_CTL_IOCTL_ELEM_WRITE);
    return 0;
}
