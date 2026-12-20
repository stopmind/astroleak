
pub const fn buffer_size<T>() -> wgpu::BufferSize {
    const {
        wgpu::BufferSize::new(size_of::<T>() as _)
            .expect("buffer cant be zero-sized")
    }
}